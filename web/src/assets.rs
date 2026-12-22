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
    pub missing: Vec<(usize, &'static str)>,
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

fn asset_file(s: &str) -> bool {
    local_asset(s).is_some_and(|(name, _)| !name.ends_with('/'))
}

fn convert(case: Option<Stdlib>, s: String) -> String {
    match case {
        Some(Stdlib::ToLowerCase) => s.to_lowercase(),
        Some(Stdlib::ToUpperCase) => s.to_uppercase(),
        _ => s,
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
    Param(ActionsId, u16),
    Join(usize),
    Bool(bool),
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Projection {
    path: Vec<u16>,
    case: Option<Stdlib>,
    // Zero collects whole files. The second walk uses one group per consumer
    // and one per operand, so a shared producer can report every affected site.
    group: usize,
}

#[derive(Clone, Default)]
struct AssetFlow {
    /// A leading `?` or `#` survives later additions such as a version number.
    starts_suffix: bool,
    has_suffix: bool,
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

    fn clear_flags(&mut self) {
        self.starts_suffix = false;
        self.has_suffix = false;
    }

    fn call(f: Stdlib, mut args: impl Iterator<Item = Self>, checking: bool) -> Self {
        use Stdlib::*;
        let mut out = args.next().unwrap_or_default();
        match f {
            ToLowerCase | ToUpperCase => out.apply_case(Some(f), checking),
            ToString => {}
            Slice | First | At | SortBy | Trim | Flat => out.clear_flags(),
            Concat => {
                for arg in args {
                    out.extend_from(&arg);
                }
                out.clear_flags();
            }
            _ if checking => return Self::source(Source::Literal(UNKNOWN.into())),
            _ => return Self::default(),
        }
        out
    }

    fn extend_from(&mut self, other: &Self) {
        self.starts_suffix |= other.starts_suffix;
        self.has_suffix |= other.has_suffix;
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

    // Apply each conversion to literals immediately. A converted literal that
    // leaves assets/ no longer contributes to the publication.
    fn apply_case(&mut self, case: Option<Stdlib>, checking: bool) {
        if case.is_none() {
            return;
        }
        for (mut source, mut p) in std::mem::take(&mut self.sources) {
            if let Source::Literal(s) = source {
                let converted = convert(case, s);
                if !checking && !asset_file(&converted) {
                    continue;
                }
                source = Source::Literal(converted);
            } else {
                p.case = case;
            }
            self.sources.insert((source, p));
        }
    }

    /// Once the consumer has selected its path, any remaining field can supply a URL.
    fn project(mut self, projection: &Projection) -> Self {
        for &index in &projection.path {
            self = self.select_field(index);
        }
        self.flatten_fields();
        self.apply_case(projection.case, projection.group != 0);
        self
    }

    fn flatten_fields(&mut self) {
        for mut field in std::mem::take(&mut self.fields).into_values() {
            field.flatten_fields();
            self.sources.extend(field.sources);
        }
    }
}

fn value_strings(value: &Value, path: &[u16], add: &mut impl FnMut(String)) {
    match value {
        exact_plan::str_value!() if path.is_empty() => add(value.text().into()),
        Value::Option(Some(inner)) => value_strings(inner, path, add),
        Value::Record(fields) if !path.is_empty() => {
            if let Some(field) = fields.get(path[0] as usize) {
                value_strings(field, &path[1..], add);
            }
        }
        Value::List(items) | Value::Record(items) => {
            for item in items.iter() {
                value_strings(item, path, add);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Output {
    Slot(u32),
    Argument(ActionsId, u16),
}

#[derive(Default)]
struct BodyFlow {
    returned: AssetFlow,
    stored: BTreeMap<Output, AssetFlow>,
}

#[derive(Default)]
struct Analysis {
    // Collection follows whole-file references through both arms. Validation
    // instead preserves the operands of each reachable concatenation.
    checking: bool,
    has_concat: bool,
    parts: Vec<[AssetFlow; 2]>,
    bodies: BTreeMap<(u32, u32, Option<ActionsId>), BodyFlow>,
}

impl Analysis {
    fn body(&mut self, plan: &Plan, code: Code, action: Option<ActionsId>) -> &BodyFlow {
        let key = (code.offset, code.len, action);
        if !self.bodies.contains_key(&key) {
            let insns = crate::plan::decode(plan, code).expect("validated code");
            let mut body = BodyFlow::default();
            body.returned = self.range(plan, action, &insns, vec![], &mut body.stored);
            self.bodies.insert(key, body);
        }
        &self.bodies[&key]
    }

    fn range(
        &mut self,
        plan: &Plan,
        action: Option<ActionsId>,
        insns: &[exact_plan::bytecode::Instruction],
        locals: Vec<AssetFlow>,
        stored: &mut BTreeMap<Output, AssetFlow>,
    ) -> AssetFlow {
        // Forward jumps let us merge every predecessor before visiting a target.
        let mut returned = AssetFlow::default();
        let mut pending = BTreeMap::from([(0, (Vec::new(), locals))]);
        #[cfg(test)]
        let mut visited = BTreeSet::new();
        while let Some((idx, (mut stack, mut locals))) = pending.pop_first() {
            let Some(&ins) = insns.get(idx) else { break };
            #[cfg(test)]
            assert!(visited.insert(idx), "revisited asset instruction {idx}");
            let a0 = ins.args[0];
            let mut next = idx + 1;
            let target = || insns.partition_point(|i| i.pc < a0 as usize);
            let checking = self.checking;
            let mut enqueue = |idx, stack: Vec<AssetFlow>, locals: Vec<AssetFlow>| {
                if idx == insns.len() {
                    if let Some(v) = stack.last() {
                        returned.extend_from(v);
                    }
                } else if let Some((a, b)) = pending.get_mut(&idx) {
                    for (old, incoming) in a.iter_mut().zip(&stack).chain(b.iter_mut().zip(&locals))
                    {
                        old.extend_from(incoming);
                    }
                } else {
                    pending.insert(idx, (stack, locals));
                }
            };

            use Source::*;
            let source = AssetFlow::source;
            match ins.op {
                Opcode::Bool if checking => stack.push(source(Bool(a0 != 0))),
                Opcode::Str => {
                    let s = plan.str(StrId(a0 as u32));
                    let mut v = AssetFlow::default();
                    if checking || asset_file(s) {
                        v = source(Literal(s.into()));
                        v.has_suffix = s.contains(['?', '#']);
                    }
                    v.starts_suffix = s.starts_with(['?', '#']);
                    stack.push(v);
                }
                Opcode::Some | Opcode::Unwrap => stack.last_mut().unwrap().clear_flags(),
                Opcode::Field => {
                    let v = stack.pop().unwrap();
                    stack.push(v.select_field(a0 as u16));
                }
                Opcode::LoadSlot => stack.push(source(Slot(a0 as u32))),
                Opcode::LoadDerive => stack.push(source(Derive(a0 as u32))),
                Opcode::LoadResource => stack.push(source(Resource(a0 as u32))),
                Opcode::LoadParam => stack.push(
                    action
                        .map(|id| source(Param(id, a0 as u16)))
                        .unwrap_or_default(),
                ),
                Opcode::LoadItem => stack.push(source(Region(a0 as u16, RegionKind::Each))),
                Opcode::LoadBound => stack.push(source(Region(a0 as u16, RegionKind::Match))),
                Opcode::Record => {
                    let count = plan.type_(TypesId(a0 as u32)).fields.len as usize;
                    let mut record = AssetFlow::default();
                    for (i, mut field) in stack.drain(stack.len() - count..).enumerate() {
                        field.clear_flags();
                        record.fields.insert(i as u16, field);
                    }
                    stack.push(record);
                }
                Opcode::List => {
                    let mut list = AssetFlow::default();
                    for v in stack.drain(stack.len() - a0 as usize..) {
                        list.extend_from(&v);
                    }
                    list.clear_flags();
                    stack.push(list);
                }
                Opcode::Concat => {
                    self.has_concat = true;
                    let rhs = stack.pop().unwrap();
                    let mut lhs = stack.pop().unwrap();
                    if checking {
                        stack.push(source(Join(self.parts.len())));
                        self.parts.push([lhs, rhs]);
                    } else {
                        // Publication retains the whole left operand only for an inline suffix.
                        lhs.has_suffix |= rhs.starts_suffix && !lhs.sources.is_empty();
                        if !lhs.has_suffix {
                            lhs.sources.clear();
                            lhs.fields.clear();
                        }
                        stack.push(lhs);
                    }
                }
                Opcode::StoreSlot => stored
                    .entry(Output::Slot(a0 as u32))
                    .or_default()
                    .extend_from(&stack.pop().unwrap()),
                Opcode::CallActionProp => {
                    for i in (0..ins.args[1] as u16).rev() {
                        stored
                            .entry(Output::Argument(ActionsId(a0 as u32), i))
                            .or_default()
                            .extend_from(&stack.pop().unwrap());
                    }
                }
                Opcode::BindLocal => locals.push(stack.pop().unwrap()),
                Opcode::LoadLocal => {
                    stack.push(locals.get(a0 as usize).cloned().unwrap_or_default())
                }
                Opcode::DropLocal => {
                    locals.pop();
                }
                Opcode::Return => next = insns.len(),
                Opcode::Jump => next = target(),
                Opcode::JumpIfFalse | Opcode::JumpIfNone => {
                    let test = (ins.op == Opcode::JumpIfFalse).then(|| stack.pop().unwrap());
                    let literal = test
                        .as_ref()
                        .filter(|f| f.sources.len() == 1)
                        .and_then(|f| f.sources.first());
                    match literal {
                        Some((Source::Bool(true), _)) => {}
                        Some((Source::Bool(false), _)) => next = target(),
                        _ => enqueue(target(), stack.clone(), locals.clone()),
                    }
                }
                Opcode::Map | Opcode::Filter => {
                    let list = stack.pop().unwrap();
                    let mut args = locals.clone();
                    args.extend([list.clone(), AssetFlow::default()]);
                    let result = self.range(plan, action, &insns[next..target()], args, stored);
                    let output = if ins.op == Opcode::Filter {
                        list
                    } else {
                        result
                    };
                    stack.push(output);
                    next = target();
                }
                Opcode::Call => {
                    let f = Stdlib::from_wire(a0 as u8).expect("validated call");
                    let args = stack.drain(stack.len().saturating_sub(f.arity())..);
                    let out = AssetFlow::call(f, args, checking);
                    stack.push(out);
                }
                _ => {
                    let (pop, produces) = plan.stack_effect(&ins).expect("calls handled above");
                    stack.truncate(stack.len().saturating_sub(pop));
                    if produces {
                        stack.push(if checking {
                            source(Literal(UNKNOWN.into()))
                        } else {
                            AssetFlow::default()
                        });
                    }
                }
            }

            enqueue(next, stack, locals);
        }
        returned
    }
}

type Context = Option<ComponentUsesId>;
type Scope = (Option<ArmsId>, Context);
type Pending = Vec<(AssetFlow, Scope, usize)>;

struct AssetWalker<'a, 'b> {
    plan: &'a Plan<'b>,
    slot_owners: BTreeMap<exact_plan::RegionsId, ComponentUsesId>,
    writers: BTreeMap<Output, Vec<u32>>,
    action_handlers: BTreeMap<ActionsId, Vec<(NodesId, HandlersId)>>,
    action_slots: BTreeMap<ActionsId, Vec<(ComponentUsesId, usize, ComponentUseActionsId)>>,
    def_uses: BTreeMap<exact_plan::ComponentDefsId, Vec<ComponentUsesId>>,
    analysis: Analysis,
    out: Vec<String>,
    seen: BTreeSet<(Source, Scope, Projection)>,
    seen_code: BTreeSet<(u32, u32, Scope, Projection)>,
    joins: BTreeMap<(usize, Scope, Option<Stdlib>), usize>,
    paths: Paths,
    #[cfg(test)]
    visits: tests::Visits,
    queue: Vec<(Code, Scope, Projection)>,
}

impl<'a, 'b> AssetWalker<'a, 'b> {
    fn new(plan: &'a Plan<'b>) -> Self {
        let mut writers: BTreeMap<Output, Vec<u32>> = BTreeMap::new();
        for (aid, action) in plan.actions.iter().enumerate() {
            let mut record = |output| writers.entry(output).or_default().push(aid as u32);
            for w in action.writes.iter() {
                record(Output::Slot(plan.writes[w.0 as usize].slot.0));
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
            analysis: Analysis::default(),
            out: Vec::new(),
            seen: BTreeSet::new(),
            seen_code: BTreeSet::new(),
            joins: BTreeMap::new(),
            paths: Paths::default(),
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

    fn arguments(
        &mut self,
        (aid, pidx): (ActionsId, u16),
        active_use: Context,
        projection: Projection,
        pending: &mut Pending,
    ) {
        let plan = self.plan;
        let scope = (None, active_use);
        self.outputs(Output::Argument(aid, pidx), scope, &projection, pending);
        for &(site, hid) in self.action_handlers.get(&aid).into_iter().flatten() {
            #[cfg(test)]
            {
                self.visits.handlers += 1;
            }
            if let Some(arg) = plan.handler(hid).args.iter().nth(pidx as usize) {
                let scope = (plan.node(site).arm, active_use);
                self.queue
                    .push((plan.arg(arg).expr, scope, projection.clone()));
            }
        }
        for &(use_id, slot_idx, act_id) in self.action_slots.get(&aid).into_iter().flatten() {
            #[cfg(test)]
            {
                self.visits.action_slots += 1;
            }
            let u = plan.component_use(use_id);
            let ua = plan.component_use_action(act_id);
            if let Some(arg) = ua.curried.iter().nth(pidx as usize) {
                let scope = (plan.caller_arm(u), None);
                self.queue
                    .push((plan.arg(arg).expr, scope, projection.clone()));
            } else if let Some(prop_action) = plan
                .def_frame(u.def)
                .and_then(|df| df.action_props.iter().nth(slot_idx))
            {
                // A forwarded handler reads the value props of this use alone.
                let source = Source::Param(prop_action, pidx - ua.curried.len as u16);
                pending.push((
                    AssetFlow::source(source).project(&projection),
                    (None, Some(use_id)),
                    projection.group,
                ));
            }
        }
    }

    fn derive(&mut self, id: u32, context: Option<ComponentUsesId>, projection: Projection) {
        let plan = self.plan;
        let prop = plan.component_prop(id);
        let context =
            context.filter(|&uid| prop.is_none_or(|(def, _)| plan.component_use(uid).def == def));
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
                        .push((plan.arg(arg).expr, (arm, None), projection.clone()));
                }
            }
        } else if let Some(d) = plan.derives.get(id as usize) {
            self.queue.push((d.body, (d.owner, context), projection));
        }
    }

    fn outputs(
        &mut self,
        output: Output,
        scope: Scope,
        projection: &Projection,
        pending: &mut Pending,
    ) {
        // Queue handler arguments in plan order before following the writes.
        let mut arguments = Vec::new();
        for &aid in self.writers.get(&output).into_iter().flatten() {
            let code = self.plan.actions[aid as usize].body;
            let body = self.analysis.body(self.plan, code, Some(ActionsId(aid)));
            if let Some(flow) = body.stored.get(&output) {
                let mut flow = flow.clone().project(projection);
                if matches!(output, Output::Slot(_)) {
                    flow.sources.retain(|(source, p)| {
                        if let Source::Param(id, i) = source {
                            arguments.push(((*id, *i), p.clone()));
                            return false;
                        }
                        true
                    });
                }
                pending.push((flow, scope, projection.group));
            }
        }
        for (arg, mut p) in arguments {
            p.group = projection.group;
            self.arguments(arg, None, p, pending);
        }
    }

    fn follow(&mut self, flow: AssetFlow, scope: Scope, group: usize) {
        let mut pending = vec![(flow, scope, group)];
        let plan = self.plan;
        while let Some((flow, scope @ (arm, context), group)) = pending.pop() {
            for (source, mut projection) in flow.sources {
                projection.group = group;
                if let Source::Literal(s) = source {
                    if group == 0 {
                        self.out.push(s);
                    } else if group > self.paths.roots {
                        self.paths.values[group].insert(s);
                    }
                    continue;
                }
                let key = (source.clone(), scope, projection.clone());
                if !self.seen.insert(key) {
                    continue;
                }
                match source {
                    Source::Literal(_) | Source::Bool(_) => {}
                    Source::Join(id) => {
                        let key = (id, scope, projection.case);
                        let left = *self.joins.entry(key).or_insert_with(|| {
                            let first = self.paths.values.len();
                            for part in &self.analysis.parts[id] {
                                let dest = self.paths.values.len();
                                self.paths.values.push(BTreeSet::new());
                                pending.push((part.clone().project(&projection), scope, dest));
                            }
                            first
                        });
                        self.paths.edges.push((group, left));
                    }
                    Source::Slot(id) => {
                        let slot = &plan.slots[id as usize];
                        let scope = (slot.owner, None);
                        self.queue.push((slot.init, scope, projection.clone()));
                        self.outputs(Output::Slot(id), scope, &projection, &mut pending);
                    }
                    Source::Param(aid, index) => {
                        self.arguments((aid, index), context, projection, &mut pending)
                    }
                    Source::Derive(id) => self.derive(id, context, projection),
                    Source::Resource(id) => {
                        if group != 0 {
                            self.paths.values[group].insert(UNKNOWN.into());
                            continue;
                        }
                        let r = &plan.resources[id as usize];
                        if let Some(next) = r.placeholder {
                            let f = AssetFlow::source(Source::Resource(next.0));
                            pending.push((f.project(&projection), scope, group));
                        }
                        for bytes in [r.initial, r.placeholder_value] {
                            if let Ok(v) = Value::from_bytes(plan.bytes(bytes)) {
                                value_strings(&v, &projection.path, &mut |s| {
                                    let s = convert(projection.case, s);
                                    if asset_file(&s) {
                                        self.out.push(s);
                                    }
                                });
                            }
                        }
                    }
                    Source::Region(depth, expected) => {
                        let Some(rid) = self.scope_region(arm, depth) else {
                            continue;
                        };
                        let region = self.plan.region(rid);
                        if region.kind == expected {
                            self.queue
                                .push((region.subject, (region.arm, context), projection));
                        }
                    }
                }
            }
        }
    }

    fn run(&mut self, code: Code, arm: Option<ArmsId>, group: usize) {
        let root = Projection {
            group,
            ..Projection::default()
        };
        self.queue.push((code, (arm, None), root));
        while let Some((code, scope, p)) = self.queue.pop() {
            let key = (code.offset, code.len, scope, p.clone());
            if code.len != 0 && self.seen_code.insert(key) {
                let body = self.analysis.body(self.plan, code, None);
                let flow = body.returned.clone().project(&p);
                self.follow(flow, scope, p.group);
            }
        }
    }
}

// NUL cannot occur in a file name. It marks an unbounded string after a known prefix.
const UNKNOWN: &str = "\0";

#[derive(Default)]
struct Paths {
    roots: usize,
    values: Vec<BTreeSet<String>>,
    edges: Vec<(usize, usize)>,
}

impl Paths {
    // Each edge concatenates two adjacent operand sets. Slot updates can feed
    // their own input. Stop at a query or fragment, which fixes the file name.
    fn resolve(&mut self, files: &Cache) {
        // Only substrings of a published path can ever assemble into one.
        // Otherwise retain just enough to recognize a split assets/ prefix.
        const ROOT: &str = "/assets/";
        let paths = std::iter::once(ROOT)
            .chain(files.keys().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\0/");
        loop {
            let mut changed = false;
            for &(dest, left) in self.edges.iter().rev() {
                let mut next = BTreeSet::new();
                for a in &self.values[left] {
                    if a.contains(['?', '#', '\0']) {
                        next.insert(a.clone());
                        continue;
                    }
                    for b in &self.values[left + 1] {
                        let mut path = format!("{a}{b}");
                        let end = path.find(['?', '#', '\0']).unwrap_or(path.len());
                        if !paths.contains(&path[..end]) || path[end..].starts_with(UNKNOWN) {
                            let keep = (0..=ROOT.len())
                                .map(|i| &ROOT[i..])
                                .find(|p| path.starts_with(p))
                                .unwrap();
                            path = format!("{keep}{UNKNOWN}");
                        } else if end < path.len() {
                            path.truncate(end + 1);
                        }
                        next.insert(path);
                    }
                }
                for value in next {
                    changed |= self.values[dest].insert(value);
                }
            }
            if !changed {
                break;
            }
        }
    }
}

fn sources(plan: &Plan, out: &mut Vec<String>) -> Vec<(usize, &'static str, Code, Option<ArmsId>)> {
    let mut dynamic = Vec::new();
    for (site, node) in plan.view_nodes() {
        for b in crate::plan::bindings(plan, &node) {
            let poster = b.id == PropId::Poster as u16;
            let media = b.id == PropId::Src as u16
                && node.node_type == exact_kernel_style::NodeType::Video as u8;
            if b.kind == BindingKind::Prop
                && (b.id == PropId::ImageSource as u16 || poster || media)
            {
                match crate::lowering::text(plan, b.expr) {
                    Ok(Some(source)) => out.push(source),
                    _ => dynamic.push((
                        site,
                        if poster { "poster" } else { "src" },
                        b.expr,
                        node.arm,
                    )),
                }
            }
        }
    }
    dynamic
}

pub(crate) fn collect(
    plan: &Plan,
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
    let mut literals = Vec::new();
    let dynamic = sources(plan, &mut literals);
    let mut walker = (!dynamic.is_empty()).then(|| AssetWalker::new(plan));
    if let Some(w) = &mut walker {
        for (_, _, code, arm) in dynamic.iter().rev() {
            w.run(*code, *arm, 0);
        }
        literals.append(&mut w.out);
    }
    for (name, _) in literals.iter().map(String::as_str).filter_map(local_asset) {
        add(&mut result, name)?;
    }
    for name in &fonts {
        add(&mut result, name)?;
    }
    // Validation can only consult the final publication. In particular, another
    // element or the manifest may already publish every path in a template.
    if let Some(mut w) = walker.filter(|w| w.analysis.has_concat) {
        w.analysis.checking = true;
        w.analysis.bodies.clear();
        w.paths.roots = dynamic.len();
        w.paths.values.resize_with(dynamic.len() + 1, BTreeSet::new);
        for (i, (_, _, code, arm)) in dynamic.iter().enumerate() {
            w.run(*code, *arm, i + 1);
        }
        w.paths.resolve(&result.fingerprints);
        for (i, (site, attr, _, _)) in dynamic.into_iter().enumerate() {
            if w.paths.values[i + 1]
                .iter()
                .filter_map(|s| local_asset(s))
                .any(|(name, _)| !result.fingerprints.contains_key(name))
            {
                result.missing.push((site, attr));
            }
        }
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
