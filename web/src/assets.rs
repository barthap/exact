//! Publish referenced local assets under content-hashed names.
use crate::plan::Plan;
use exact_kernel_style::PropId;
use exact_plan::{
    bytecode::{instructions, MAX_VALUE_DEPTH},
    ActionsId, ArmsId, BindingKind, Code, ComponentUseActionsId, ComponentUsesId, HandlersId,
    NodesId, Opcode, RegionKind, Stdlib, StrId, TypesId, Value,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

#[path = "app_head.rs"]
mod head;

pub(crate) type FileKey = (u64, u64, i64, i64);

#[derive(PartialEq, Eq, Clone, Copy)]
pub(crate) struct Stamp {
    pub key: FileKey,
    pub len: u64,
    pub is_dir: bool,
}

impl Stamp {
    pub fn read(path: &Path, follow: bool) -> io::Result<Self> {
        #[cfg(unix)]
        let (meta, key) = {
            use std::os::unix::fs::MetadataExt;
            let m = if follow {
                fs::metadata(path)
            } else {
                fs::symlink_metadata(path)
            }?;
            let key = (m.dev(), m.ino(), m.mtime(), m.mtime_nsec());
            (m, key)
        };
        #[cfg(windows)]
        let (meta, key) = {
            use std::os::windows::fs::MetadataExt;
            let (m, (volume, index)) = exact_filesystem::metadata_with_identity(path, follow)?;
            // FILETIME counts 100 ns ticks from 1601. Receipts use Unix seconds and nanoseconds.
            let ticks = m.last_write_time();
            let seconds = (ticks / 10_000_000) as i64 - 11_644_473_600;
            let nanos = (ticks % 10_000_000) as i64 * 100;
            (m, (volume, index, seconds, nanos))
        };
        Ok(Self {
            key,
            len: meta.len(),
            is_dir: meta.is_dir(),
        })
    }
}

#[derive(Clone)]
pub(crate) struct Fingerprint {
    stamp: Stamp,
    pub digest: String,
    woff2_digest: Option<String>,
    pub published_path: String,
    pub dims: Option<Option<(u32, u32)>>,
    emitted: Option<Emitted>,
}

#[derive(Clone)]
struct Emitted {
    path: PathBuf,
    stamp: Stamp,
    brotli: Option<usize>,
}

impl Fingerprint {
    pub fn published_digest(&self) -> &str {
        self.woff2_digest.as_deref().unwrap_or(&self.digest)
    }

    pub fn reuse(&self, to: &Path) -> std::io::Result<(u64, Option<usize>)> {
        let emitted = self
            .emitted
            .as_ref()
            .ok_or_else(|| std::io::Error::other("the asset has no installed artifact"))?;
        if Stamp::read(&emitted.path, false)? != emitted.stamp {
            return Err(std::io::Error::other("the installed asset changed"));
        }
        fs::hard_link(&emitted.path, to)?;
        Ok((emitted.stamp.len, emitted.brotli))
    }

    pub fn installed(
        &mut self,
        staged: &Path,
        published: PathBuf,
        brotli: Option<usize>,
    ) -> std::io::Result<()> {
        self.emitted = Some(Emitted {
            path: published,
            stamp: Stamp::read(staged, true)?,
            brotli,
        });
        Ok(())
    }
}

pub(crate) type Cache = BTreeMap<String, Fingerprint>;

#[derive(Default)]
pub(crate) struct Collected {
    pub head: String,
    pub warnings: Vec<exact_diag::Diagnostic>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub fingerprints: Cache,
    pub reads: usize,
    pub hashed: usize,
}

impl Collected {
    pub(crate) fn dims(&self) -> BTreeMap<String, (u32, u32)> {
        self.fingerprints
            .iter()
            .filter_map(|(name, fp)| fp.dims.flatten().map(|d| (name.clone(), d)))
            .collect()
    }

    pub(crate) fn urls(&self) -> BTreeMap<String, String> {
        self.fingerprints
            .iter()
            .map(|(name, fp)| (name.clone(), fp.published_path.clone()))
            .collect()
    }
}

/// Content-hashed immutable path for a local `assets/*` file (`LLP 1240.006` D1):
/// `assets/dir/hero.svg` -> `assets/dir/hero.<12hex>.svg`, or `assets/dir/blob.<12hex>` if extensionless.
pub(crate) fn hashed_path(name: &str, digest: &str) -> String {
    let short = &digest[..12.min(digest.len())];
    let (dir, file) = name.split_at(name.rfind('/').map_or(0, |i| i + 1));
    match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            format!("{dir}{stem}.{short}.{ext}")
        }
        _ => format!("{name}.{short}"),
    }
}

fn local_asset(source: &str) -> Option<(&str, &str)> {
    let path = source.strip_prefix('/').unwrap_or(source);
    path.starts_with("assets/").then_some(())?;
    Some(path.split_at(path.find(['?', '#']).unwrap_or(path.len())))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
enum CaseTransform {
    #[default]
    Identity,
    Lower,
    Upper,
}

impl CaseTransform {
    fn apply(self, s: String) -> String {
        match self {
            Self::Identity => s,
            Self::Lower => s.to_lowercase(),
            Self::Upper => s.to_uppercase(),
        }
    }
}

// Keep the traversal order stable when several sources refer to missing files.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Literal(String),
    Derive(u32),
    Slot(u32),
    Resource(u32),
    Region(u16, RegionKind),
    Param(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tail {
    Path,
    QueryOrFragment,
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Projection {
    path: Vec<u16>,
    case: CaseTransform,
    tail: Option<Tail>,
}

#[derive(Clone, Default)]
struct AssetFlow {
    /// A leading `?` or `#` survives later additions such as a version number.
    url_suffix: bool,
    /// Keep unrelated fields out of the selected image source.
    fields: BTreeMap<u16, AssetFlow>,
    sources: BTreeSet<(Source, Projection)>,
}

impl AssetFlow {
    fn source(source: Source) -> Self {
        Self {
            sources: BTreeSet::from([(source, Projection::default())]),
            ..Self::default()
        }
    }

    fn call(f: Stdlib, mut args: impl Iterator<Item = Self>) -> Self {
        use Stdlib::*;
        let mut out = args.next().unwrap_or_default();
        match f {
            ToLowerCase => out.transform(CaseTransform::Lower, None),
            ToUpperCase => out.transform(CaseTransform::Upper, None),
            ToString => {}
            Slice | First | At | SortBy | Trim | Flat => out.url_suffix = false,
            Concat => {
                for arg in args {
                    out.extend_from(&arg);
                }
                out.url_suffix = false;
            }
            _ => return Self::default(),
        }
        out
    }

    fn extend_from(&mut self, other: &Self) {
        self.url_suffix |= other.url_suffix;
        for (&idx, field_flow) in &other.fields {
            self.fields.entry(idx).or_default().extend_from(field_flow);
        }
        self.sources.extend(other.sources.iter().cloned());
    }

    /// Follow just the selected field of a constructed record. Carry the selection
    /// back to producers whose values are only known when the walker reaches them.
    fn select_field(mut self, index: u16) -> Self {
        let mut selected = self.fields.remove(&index).unwrap_or_default();
        for (source, mut projection) in self.sources {
            if projection.path.len() < MAX_VALUE_DEPTH as usize {
                projection.path.push(index);
            }
            selected.sources.insert((source, projection));
        }
        selected
    }

    // The outermost case conversion wins. The innermost concatenation
    // decides whether later additions change the file name in `${path}?v=${version}`.
    fn transform(&mut self, case: CaseTransform, tail: Option<Tail>) {
        if case == CaseTransform::Identity && tail.is_none() {
            return;
        }
        self.sources = std::mem::take(&mut self.sources)
            .into_iter()
            .map(|(source, mut projection)| {
                if case != CaseTransform::Identity {
                    projection.case = case;
                }
                projection.tail = projection.tail.or(tail);
                (source, projection)
            })
            .collect();
    }

    /// Once the consumer has selected its path, any remaining field can supply a URL.
    fn project(mut self, projection: &Projection) -> Self {
        for &index in &projection.path {
            self = self.select_field(index);
        }
        self.flatten_fields();
        self.transform(projection.case, projection.tail);
        self
    }

    fn flatten_fields(&mut self) {
        for mut field in std::mem::take(&mut self.fields).into_values() {
            field.flatten_fields();
            self.sources.extend(field.sources);
        }
    }
}

impl Projection {
    fn collect_path(&self, source: String, out: &mut Vec<String>) -> Result<(), String> {
        let source = self.case.apply(source);
        if let Some((name, suffix)) = local_asset(&source) {
            if self.tail == Some(Tail::Path) && suffix.is_empty() {
                return Err(source);
            }
            if !name.ends_with('/') {
                out.push(source);
            }
        }
        Ok(())
    }

    fn collect_value(
        &self,
        value: &Value,
        path: &[u16],
        out: &mut Vec<String>,
    ) -> Result<(), String> {
        match value {
            exact_plan::str_value!() if path.is_empty() => {
                self.collect_path(value.text().into(), out)?
            }
            Value::Option(Some(inner)) => self.collect_value(inner, path, out)?,
            Value::Record(fields) if !path.is_empty() => {
                if let Some(field) = fields.get(path[0] as usize) {
                    self.collect_value(field, &path[1..], out)?;
                }
            }
            Value::List(items) | Value::Record(items) => {
                for item in items.iter() {
                    self.collect_value(item, path, out)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Output {
    Slot(u32),
    Argument(ActionsId, u16),
}

struct BodyFlow {
    returned: AssetFlow,
    stored: BTreeMap<Output, AssetFlow>,
}

fn analyze_flow(plan: &Plan, code: Code) -> Option<BodyFlow> {
    let insns = crate::plan::decode(plan, code).ok()?;
    let pc_map: BTreeMap<usize, usize> = insns
        .iter()
        .enumerate()
        .map(|(i, ins)| (ins.pc, i))
        .collect();
    let mut stored: BTreeMap<Output, AssetFlow> = BTreeMap::new();
    let returned = analyze_flow_range(plan, &insns, &pc_map, 0, insns.len(), &[], &mut stored);
    Some(BodyFlow { returned, stored })
}

fn join_flow_vec(cur: &mut Vec<AssetFlow>, incoming: &[AssetFlow]) {
    if cur.len() < incoming.len() {
        cur.resize_with(incoming.len(), AssetFlow::default);
    }
    for (c, i) in cur.iter_mut().zip(incoming) {
        c.extend_from(i);
    }
}

fn analyze_flow_range(
    plan: &Plan,
    insns: &[exact_plan::bytecode::Instruction],
    pc_map: &BTreeMap<usize, usize>,
    start: usize,
    end: usize,
    init_locals: &[AssetFlow],
    stored: &mut BTreeMap<Output, AssetFlow>,
) -> AssetFlow {
    #[cfg(test)]
    let mut visited = BTreeSet::new();
    if start >= end {
        return AssetFlow::default();
    }
    // Plan jumps only go forward. Visit targets in instruction order so every
    // predecessor contributes before we run the shared tail, then drop the join.
    let mut pending = BTreeMap::from([(start, (Vec::new(), init_locals.to_vec()))]);
    let mut returned = AssetFlow::default();
    while let Some((mut idx, (mut stack, mut locals))) = pending.pop_first() {
        while idx < end {
            let mut enqueue = |target, stack: Vec<AssetFlow>, locals: Vec<AssetFlow>| {
                if target == end {
                    if let Some(top) = stack.last() {
                        returned.extend_from(top);
                    }
                } else if target < end {
                    if let Some((old_stack, old_locals)) = pending.get_mut(&target) {
                        join_flow_vec(old_stack, &stack);
                        join_flow_vec(old_locals, &locals);
                    } else {
                        pending.insert(target, (stack, locals));
                    }
                }
            };
            #[cfg(test)]
            assert!(visited.insert(idx), "revisited asset instruction {idx}");
            let ins = insns[idx];
            let a0 = ins.args[0];
            let mut next_idx = Some(idx + 1);

            match ins.op {
                Opcode::Str => {
                    let s = plan.str(StrId(a0 as u32));
                    stack.push(if local_asset(s).is_some() {
                        AssetFlow::source(Source::Literal(s.to_owned()))
                    } else {
                        AssetFlow {
                            url_suffix: s.starts_with(['?', '#']),
                            ..AssetFlow::default()
                        }
                    });
                }
                Opcode::Some | Opcode::Unwrap => {
                    let mut v = stack.pop().unwrap_or_default();
                    v.url_suffix = false;
                    stack.push(v);
                }
                Opcode::Field => {
                    let v = stack.pop().unwrap_or_default();
                    stack.push(v.select_field(a0 as u16));
                }
                Opcode::LoadSlot => stack.push(AssetFlow::source(Source::Slot(a0 as u32))),
                Opcode::LoadDerive => stack.push(AssetFlow::source(Source::Derive(a0 as u32))),
                Opcode::LoadResource => stack.push(AssetFlow::source(Source::Resource(a0 as u32))),
                Opcode::LoadParam => stack.push(AssetFlow::source(Source::Param(a0 as u16))),
                Opcode::LoadItem => stack.push(AssetFlow::source(Source::Region(
                    a0 as u16,
                    RegionKind::Each,
                ))),
                Opcode::LoadBound => stack.push(AssetFlow::source(Source::Region(
                    a0 as u16,
                    RegionKind::Match,
                ))),
                Opcode::Record => {
                    let count = plan.type_(TypesId(a0 as u32)).fields.len as usize;
                    let mut fields = BTreeMap::new();
                    for fi in (0..count).rev() {
                        if let Some(mut v) = stack.pop() {
                            v.url_suffix = false;
                            fields.insert(fi as u16, v);
                        }
                    }
                    stack.push(AssetFlow {
                        fields,
                        ..AssetFlow::default()
                    });
                }
                Opcode::List => {
                    let mut merged = AssetFlow::default();
                    for _ in 0..(a0 as usize) {
                        if let Some(mut v) = stack.pop() {
                            v.url_suffix = false;
                            merged.extend_from(&v);
                        }
                    }
                    stack.push(merged);
                }
                Opcode::Concat => {
                    let rhs = stack.pop().unwrap_or_default();
                    let mut lhs = stack.pop().unwrap_or_default();
                    // Only the left operand can start a local URL. A remote URL may
                    // contain an identical /assets/ segment later in the path.
                    let tail = if rhs.url_suffix {
                        Tail::QueryOrFragment
                    } else {
                        Tail::Path
                    };
                    lhs.transform(CaseTransform::Identity, Some(tail));
                    stack.push(lhs);
                }
                Opcode::StoreSlot => {
                    let v = stack.pop().unwrap_or_default();
                    stored
                        .entry(Output::Slot(a0 as u32))
                        .or_default()
                        .extend_from(&v);
                }
                Opcode::CallActionProp => {
                    for i in (0..ins.args[1] as u16).rev() {
                        if let Some(arg) = stack.pop() {
                            stored
                                .entry(Output::Argument(ActionsId(a0 as u32), i))
                                .or_default()
                                .extend_from(&arg);
                        }
                    }
                }
                Opcode::BindLocal => {
                    locals.push(stack.pop().unwrap_or_default());
                }
                Opcode::LoadLocal => {
                    stack.push(locals.get(a0 as usize).cloned().unwrap_or_default());
                }
                Opcode::DropLocal => {
                    locals.pop();
                }
                Opcode::Return => {
                    if let Some(top) = stack.pop() {
                        returned.extend_from(&top);
                    }
                    next_idx = None;
                }
                Opcode::Jump => {
                    let target = pc_map.get(&(a0 as usize)).copied().unwrap_or(end);
                    enqueue(target, stack, locals);
                    break;
                }
                Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                    if ins.op == Opcode::JumpIfFalse {
                        stack.pop();
                    }
                    let target = pc_map.get(&(a0 as usize)).copied().unwrap_or(end);
                    enqueue(target, stack.clone(), locals.clone());
                }
                Opcode::Map | Opcode::Filter => {
                    let list_flow = stack.pop().unwrap_or_default();
                    let cb_end = pc_map.get(&(a0 as usize)).copied().unwrap_or(end);
                    let mut cb_locals = locals.clone();
                    cb_locals.push(list_flow.clone());
                    cb_locals.push(AssetFlow::default());
                    let cb_out = analyze_flow_range(
                        plan,
                        insns,
                        pc_map,
                        idx + 1,
                        cb_end,
                        &cb_locals,
                        stored,
                    );
                    stack.push(if ins.op == Opcode::Filter {
                        list_flow
                    } else {
                        cb_out
                    });
                    next_idx = Some(cb_end);
                }
                Opcode::Call => {
                    let f = Stdlib::from_wire(a0 as u8).expect("validated call");
                    let args = stack.drain(stack.len().saturating_sub(f.arity())..);
                    let out = AssetFlow::call(f, args);
                    stack.push(out);
                }
                _ => {
                    let (pop, produces) = plan.stack_effect(&ins).expect("calls handled above");
                    stack.truncate(stack.len().saturating_sub(pop));
                    if produces {
                        stack.push(AssetFlow::default());
                    }
                }
            }

            match next_idx {
                None => break,
                Some(next) if next >= end => {
                    if let Some(top) = stack.last() {
                        returned.extend_from(top);
                    }
                    break;
                }
                Some(next) => {
                    if let Some((other_stack, other_locals)) = pending.remove(&next) {
                        join_flow_vec(&mut stack, &other_stack);
                        join_flow_vec(&mut locals, &other_locals);
                    }
                    idx = next;
                }
            }
        }
    }

    returned
}

struct AssetWalker<'a, 'b> {
    plan: &'a Plan<'b>,
    slot_owners: BTreeMap<exact_plan::RegionsId, ComponentUsesId>,
    writers: BTreeMap<Output, Vec<u32>>,
    action_handlers: BTreeMap<ActionsId, Vec<(NodesId, HandlersId)>>,
    action_slots: BTreeMap<ActionsId, Vec<(ComponentUsesId, usize, ComponentUseActionsId)>>,
    def_uses: BTreeMap<exact_plan::ComponentDefsId, Vec<ComponentUsesId>>,
    action_flows: BTreeMap<u32, Option<BodyFlow>>,
    out: Vec<String>,
    seen_code: BTreeSet<(
        u32,
        u32,
        Option<ArmsId>,
        Option<ComponentUsesId>,
        Projection,
    )>,
    seen_slots: BTreeSet<(u32, Projection)>,
    seen_derives: BTreeSet<(u32, Option<ComponentUsesId>, Projection)>,
    seen_resources: BTreeSet<(u32, Projection)>,
    seen_regions: BTreeSet<(u32, Option<ComponentUsesId>, Projection)>,
    seen_action_params: BTreeSet<(u32, u16, Option<ComponentUsesId>, Projection)>,
    #[cfg(test)]
    visits: tests::Visits,
    queue: Vec<(Code, Option<ArmsId>, Option<ComponentUsesId>, Projection)>,
}

impl<'a, 'b> AssetWalker<'a, 'b> {
    fn new(plan: &'a Plan<'b>) -> Self {
        let mut writers: BTreeMap<Output, Vec<u32>> = BTreeMap::new();
        for (aid, action) in plan.actions.iter().enumerate() {
            let mut record = |output| writers.entry(output).or_default().push(aid as u32);
            for w in action.writes.iter() {
                record(Output::Slot(plan.writes[w.0 as usize].slot.0));
            }
            if !action.writes.is_empty() && plan.component_use_actions.is_empty() {
                continue;
            }
            let code = plan.code(action.body);
            if action.writes.is_empty()
                || (!plan.component_use_actions.is_empty()
                    && code.contains(&(Opcode::CallActionProp as u8)))
            {
                for ins in instructions(code).flatten() {
                    let id = ins.args[0] as u32;
                    if ins.op == Opcode::StoreSlot && action.writes.is_empty() {
                        record(Output::Slot(id));
                    } else if ins.op == Opcode::CallActionProp {
                        for arg in 0..ins.args[1] as u16 {
                            record(Output::Argument(ActionsId(id), arg));
                        }
                    }
                }
            }
        }
        let mut action_handlers: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (site, node) in plan.view_nodes() {
            for hid in node.handlers.iter() {
                let entry = action_handlers.entry(plan.handler(hid).action);
                entry.or_default().push((NodesId(site as u32), hid));
            }
        }
        let mut slot_owners = BTreeMap::new();
        let mut action_slots: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for uf in &plan.component_use_frames {
            if let Some(arm) = uf.slot_arm {
                slot_owners.insert(plan.arm(arm).region, uf.use_id);
            }
            for (slot_idx, act_id) in uf.action_args.iter().enumerate() {
                let entry = action_slots.entry(plan.component_use_action(act_id).target);
                entry.or_default().push((uf.use_id, slot_idx, act_id));
            }
        }
        let mut def_uses: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (idx, u) in plan.component_uses.iter().enumerate() {
            def_uses
                .entry(u.def)
                .or_default()
                .push(ComponentUsesId(idx as u32));
        }
        Self {
            plan,
            slot_owners,
            writers,
            action_handlers,
            action_slots,
            def_uses,
            action_flows: BTreeMap::new(),
            out: Vec::new(),
            seen_code: BTreeSet::new(),
            seen_slots: BTreeSet::new(),
            seen_derives: BTreeSet::new(),
            seen_resources: BTreeSet::new(),
            seen_regions: BTreeSet::new(),
            seen_action_params: BTreeSet::new(),
            #[cfg(test)]
            visits: tests::Visits::default(),
            queue: Vec::new(),
        }
    }

    /// Slot fills inherit the caller's scope. Only lexical regions consume depth.
    fn scope_region(
        &self,
        mut arm: Option<ArmsId>,
        mut depth: u16,
    ) -> Option<exact_plan::RegionsId> {
        let mut hops = 0;
        while let Some(id) = arm {
            let rid = self.plan.arm(id).region;
            if let Some(&uid) = self.slot_owners.get(&rid) {
                hops += 1;
                (hops <= self.plan.component_use_frames.len()).then_some(())?;
                let u = self.plan.component_use(uid);
                arm = self.plan.caller_arm(u);
            } else if depth == 0 {
                return Some(rid);
            } else {
                depth -= 1;
                hops = 0;
                arm = self.plan.region(rid).arm;
            }
        }
        None
    }

    fn enqueue_action_param(
        &mut self,
        action_id: ActionsId,
        param_idx: u16,
        projection: &Projection,
        flows: &mut Vec<(AssetFlow, Option<ArmsId>, Option<ComponentUsesId>)>,
    ) {
        let mut pending = vec![(action_id, param_idx, None, projection.clone())];
        while let Some((aid, pidx, active_use, projection)) = pending.pop() {
            if !self
                .seen_action_params
                .insert((aid.0, pidx, active_use, projection.clone()))
            {
                continue;
            }
            for (caller, flow) in self.outputs(Output::Argument(aid, pidx), &projection) {
                for (source, selection) in &flow.sources {
                    if let Source::Param(index) = source {
                        pending.push((caller, *index, active_use, selection.clone()));
                    }
                }
                flows.push((flow, None, active_use));
            }
            for &(site, hid) in self.action_handlers.get(&aid).into_iter().flatten() {
                #[cfg(test)]
                {
                    self.visits.handlers += 1;
                }
                if let Some(arg) = self.plan.handler(hid).args.iter().nth(pidx as usize) {
                    self.queue.push((
                        self.plan.arg(arg).expr,
                        self.plan.node(site).arm,
                        active_use,
                        projection.clone(),
                    ));
                }
            }
            for &(use_id, slot_idx, act_id) in self.action_slots.get(&aid).into_iter().flatten() {
                #[cfg(test)]
                {
                    self.visits.action_slots += 1;
                }
                let u = self.plan.component_use(use_id);
                let ua = self.plan.component_use_action(act_id);
                if let Some(arg) = ua.curried.iter().nth(pidx as usize) {
                    self.queue.push((
                        self.plan.arg(arg).expr,
                        self.plan.caller_arm(u),
                        None,
                        projection.clone(),
                    ));
                } else if let Some(prop_action) = self
                    .plan
                    .def_frame(u.def)
                    .and_then(|df| df.action_props.iter().nth(slot_idx))
                {
                    // A forwarded handler reads the value props of this use alone.
                    pending.push((
                        prop_action,
                        pidx - ua.curried.len as u16,
                        Some(use_id),
                        projection.clone(),
                    ));
                }
            }
        }
    }

    fn derive(&mut self, id: u32, context: Option<ComponentUsesId>, projection: Projection) {
        let plan = self.plan;
        let prop = plan.component_prop(id);
        let context =
            context.filter(|&uid| prop.is_none_or(|(def, _)| plan.component_use(uid).def == def));
        if !self.seen_derives.insert((id, context, projection.clone())) {
            return;
        }
        if let Some((def, index)) = prop {
            let uses = match &context {
                Some(uid) => std::slice::from_ref(uid),
                None => self.def_uses.get(&def).map_or(&[][..], Vec::as_slice),
            };
            for &uid in uses {
                #[cfg(test)]
                {
                    self.visits.uses += 1;
                }
                let u = plan.component_use(uid);
                if let Some(arg) = u.args.iter().nth(index as usize) {
                    let arm = self.plan.caller_arm(u);
                    self.queue
                        .push((plan.arg(arg).expr, arm, None, projection.clone()));
                }
            }
        } else if let Some(d) = plan.derives.get(id as usize) {
            self.queue.push((d.body, d.owner, context, projection));
        }
    }

    fn resource(&mut self, mut id: u32, projection: Projection) -> Result<(), String> {
        while self.seen_resources.insert((id, projection.clone())) {
            let Some(r) = self.plan.resources.get(id as usize) else {
                break;
            };
            for bytes in [r.initial, r.placeholder_value] {
                if bytes.len != 0 {
                    if let Ok(v) = Value::from_bytes(self.plan.bytes(bytes)) {
                        projection.collect_value(&v, &projection.path, &mut self.out)?;
                    }
                }
            }
            let Some(next) = r.placeholder else {
                break;
            };
            id = next.0;
        }
        Ok(())
    }

    fn outputs(&mut self, output: Output, projection: &Projection) -> Vec<(ActionsId, AssetFlow)> {
        let plan = self.plan;
        self.writers
            .get(&output)
            .into_iter()
            .flatten()
            .filter_map(|&aid| {
                let body = self
                    .action_flows
                    .entry(aid)
                    .or_insert_with(|| analyze_flow(plan, plan.actions[aid as usize].body));
                let flow = body.as_ref()?.stored.get(&output)?;
                Some((ActionsId(aid), flow.clone().project(projection)))
            })
            .collect()
    }

    fn slot(
        &mut self,
        id: u32,
        projection: Projection,
        pending: &mut Vec<(AssetFlow, Option<ArmsId>, Option<ComponentUsesId>)>,
    ) {
        if !self.seen_slots.insert((id, projection.clone())) {
            return;
        }
        let plan = self.plan;
        let slot = plan.slots.get(id as usize);
        if let Some(slot) = slot {
            self.queue
                .push((slot.init, slot.owner, None, projection.clone()));
        }
        for (aid, write) in self.outputs(Output::Slot(id), &projection) {
            for (source, selection) in &write.sources {
                if let Source::Param(index) = source {
                    self.enqueue_action_param(aid, *index, selection, pending);
                }
            }
            pending.push((write, slot.and_then(|s| s.owner), None));
        }
    }

    fn follow(
        &mut self,
        flow: AssetFlow,
        arm: Option<ArmsId>,
        context: Option<ComponentUsesId>,
    ) -> Result<(), String> {
        let mut pending = vec![(flow, arm, context)];
        while let Some((flow, arm, context)) = pending.pop() {
            for (source, projection) in flow.sources {
                match source {
                    Source::Literal(s) => projection.collect_path(s, &mut self.out)?,
                    Source::Derive(id) => self.derive(id, context, projection),
                    Source::Resource(id) => self.resource(id, projection)?,
                    Source::Region(depth, expected) => {
                        let Some(rid) = self.scope_region(arm, depth) else {
                            continue;
                        };
                        let region = self.plan.region(rid);
                        let key = (rid.0, context, projection.clone());
                        if region.kind == expected && self.seen_regions.insert(key) {
                            let outer = region.arm;
                            self.queue
                                .push((region.subject, outer, context, projection));
                        }
                    }
                    Source::Slot(id) => self.slot(id, projection, &mut pending),
                    // A slot write resolves its parameters while the action is in scope.
                    Source::Param(_) => {}
                }
            }
        }
        Ok(())
    }

    fn run(&mut self, code: Code, arm: Option<ArmsId>) -> Result<(), String> {
        self.queue.push((code, arm, None, Projection::default()));
        while let Some((code, arm, context, projection)) = self.queue.pop() {
            let key = (code.offset, code.len, arm, context, projection.clone());
            if code.len != 0 && self.seen_code.insert(key) {
                if let Some(body) = analyze_flow(self.plan, code) {
                    self.follow(body.returned.project(&projection), arm, context)?;
                }
            }
        }
        Ok(())
    }
}

/// Return the consuming site and local prefix if a file name is built from parts.
pub(crate) fn sources(plan: &Plan) -> Result<Vec<String>, (usize, String)> {
    let mut sources = Vec::new();
    let mut dynamic = Vec::new();
    for (site, node) in plan.view_nodes() {
        for binding in crate::plan::bindings(plan, &node) {
            let is_media_src = binding.id == PropId::Src as u16
                && node.node_type == exact_kernel_style::NodeType::Video as u8;
            if binding.kind != BindingKind::Prop
                || !(binding.id == PropId::ImageSource as u16
                    || binding.id == PropId::Poster as u16
                    || is_media_src)
            {
                continue;
            }
            match crate::lowering::text(plan, binding.expr) {
                Ok(Some(source)) => sources.push(source),
                _ => dynamic.push((site, binding.expr, node.arm)),
            }
        }
    }
    if !dynamic.is_empty() {
        let mut walker = AssetWalker::new(plan);
        for (site, expr, arm) in dynamic.into_iter().rev() {
            walker.run(expr, arm).map_err(|prefix| (site, prefix))?;
        }
        sources.extend(walker.out);
    }
    Ok(sources)
}

pub(crate) fn collect(
    plan: &Plan,
    sources: Vec<String>,
    app: &Path,
    manifest: Option<&serde_json::Value>,
    installed: Option<&Cache>,
    emit: bool,
    resolve: &mut crate::ResolveInput,
) -> Result<Collected, String> {
    let mut result = Collected::default();
    let fonts: BTreeSet<_> = plan
        .faces
        .iter()
        .filter_map(|face| local_asset(plan.str(face.source)).map(|(name, _)| name))
        .collect();
    let mut add = |result: &mut Collected, name: &str| -> Result<(), String> {
        if result.fingerprints.contains_key(name) {
            return Ok(());
        }
        if name
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
        {
            return Err(format!(
                "Local asset {name} needs a path without empty or dot segments"
            ));
        }
        let path = resolve(&app.join(name)).map_err(|e| {
            format!("Cannot open local asset {name}: {e}; add it to the app or correct its source")
        })?;
        if !path.starts_with(app) {
            return Err(format!(
                "Local asset {name} escapes the app; put its bytes inside the app directory"
            ));
        }
        let refused = |error: std::io::Error| {
            format!("Cannot read local asset {name}: {error}; restore its readable bytes")
        };
        let stamp = Stamp::read(&path, true).map_err(refused)?;
        let font = fonts.contains(name);
        let prior = installed
            .and_then(|assets| assets.get(name))
            .filter(|asset| asset.woff2_digest.is_some() == font);
        if let Some(previous) = prior.filter(|asset| {
            asset.stamp == stamp && asset.dims.is_some() && (!emit || asset.emitted.is_some())
        }) {
            result.fingerprints.insert(name.into(), previous.clone());
            return Ok(());
        }
        let bytes = fs::read(&path).map_err(refused)?;
        if Stamp::read(&path, true).map_err(refused)? != stamp {
            return Err(format!(
                "Local asset {name} changed while reading it; save the asset and retry"
            ));
        }
        result.reads += 1;
        result.hashed += bytes.len();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let dims = Some(crate::img_dims::decode(&bytes));
        // The build record tracks the source. The URL and artifact identify the served bytes.
        let (published_path, woff2_digest, bytes) = if font {
            let encoded = crate::woff2::encode(&bytes).map_err(|why| {
                format!("Cannot encode the font {name} as WOFF2 because {why}. Use a valid TTF or OTF file")
            })?;
            result.hashed += encoded.len();
            let hash = format!("{:x}", Sha256::digest(&encoded));
            let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
            (
                hashed_path(&format!("{stem}.woff2"), &hash),
                Some(hash),
                encoded,
            )
        } else {
            (hashed_path(name, &digest), None, bytes)
        };
        let emitted = prior
            .filter(|asset| asset.digest == digest)
            .and_then(|asset| asset.emitted.clone());
        result.fingerprints.insert(
            name.into(),
            Fingerprint {
                stamp,
                digest,
                woff2_digest,
                published_path: published_path.clone(),
                dims,
                emitted,
            },
        );
        if emit {
            result.files.insert(published_path, bytes);
        }
        Ok(())
    };
    if let Some(m) = manifest {
        head::emit(plan, m, &mut result, &mut add)?;
    }
    for row in &plan.icons {
        if let Some(file) = exact_core_plan::icons::icon_of(plan, row).and_then(icon_file) {
            add(&mut result, &file)?;
        }
    }
    for (name, _) in sources.iter().map(String::as_str).filter_map(local_asset) {
        add(&mut result, name)?;
    }
    for name in &fonts {
        add(&mut result, name)?;
    }
    Ok(result)
}

pub(crate) fn icon_file(icon: exact_kernel_style::Icon<'_>) -> Option<String> {
    (icon.path.is_empty() && !icon.svg.is_empty()).then(|| format!("assets/{}", icon.svg))
}

pub(crate) fn fingerprint(digest: &mut Sha256, assets: &Cache, inputs: &BTreeMap<String, Vec<u8>>) {
    for (name, asset) in assets {
        if inputs.contains_key(name) {
            continue;
        }
        digest.update(b"exact-static-asset\0");
        digest.update((name.len() as u64).to_le_bytes());
        digest.update(name);
        digest.update(asset.stamp.len.to_le_bytes());
        digest.update(asset.digest.as_bytes());
    }
}

/// Collected asset names are relative to the publication, independent of route depth.
pub(crate) fn url(source: &str) -> std::borrow::Cow<'_, str> {
    if source.starts_with("assets/") {
        format!("/{source}").into()
    } else {
        source.into()
    }
}

/// Resolve an authored image source against the plan's content-hashed asset map (`LLP 1240.006` D1),
/// preserving any `?query` or `#fragment` suffix.
pub(crate) fn url_for<'a>(plan: &Plan, source: &'a str) -> std::borrow::Cow<'a, str> {
    if let Some((name, suffix)) = local_asset(source) {
        if let Some(published) = plan.facts.asset_urls.get(name) {
            return format!("/{published}{suffix}").into();
        }
    }
    url(source)
}

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;
