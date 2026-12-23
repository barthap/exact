let fieldResize;
function watchCaret(n){
  if(n.localName!=='textarea'||typeof ResizeObserver!=='function')return;
  fieldResize??=new ResizeObserver(entries=>{
    for(const {target} of entries)resizeField(target);
  });
  n.addEventListener('focus',()=>fieldResize.observe(n));
  n.addEventListener('blur',()=>{
    fieldResize.unobserve(n);
    n._caret=null;
  });
  n.addEventListener('scroll',()=>{
    const previous=n._caret;
    if(previous&&n.clientHeight===previous.height&&n.clientWidth+'px'===previous.mirror.style.width)
      previous.offset=n.scrollTop;
  });
  if(n===document.activeElement)fieldResize.observe(n);
}
function resizeField(n){
  if(n!==document.activeElement)return fieldResize.unobserve(n);
  if(!n.clientHeight)return;
  const previous=n._caret,mirror=fieldMirror(n);
  if(previous&&!n.readOnly&&n.scrollHeight>n.clientHeight){
    const end=n.selectionDirection==='backward'?n.selectionStart:n.selectionEnd;
    const old=fieldRect(previous.mirror,n.value,end,end);
    // A sliver of the line can remain after scrolling away from the selection.
    const center=old.top+old.height/2-previous.offset;
    if(center>=0&&center<previous.height){
      const line=fieldRect(mirror,n.value,end,end);
      if(line.bottom>n.scrollTop+n.clientHeight)n.scrollTop=line.bottom+parseFloat(mirror.style.paddingBottom)+1-n.clientHeight;
      else if(line.top<n.scrollTop)n.scrollTop=line.top-parseFloat(mirror.style.paddingTop)-1;
    }
  }
  n._caret={mirror,height:n.clientHeight,offset:n.scrollTop};
}
