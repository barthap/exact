// Measure UTF-16 offsets outside the editor so focus and selection stay put.
function fieldMirror(node){
  const mirror=document.createElement('div'),style=getComputedStyle(node);
  for(const property of ['fontFamily','fontSize','fontStyle','fontWeight','lineHeight','letterSpacing','wordSpacing','tabSize','direction','textAlign','textIndent','textTransform','whiteSpace','overflowWrap','padding'])
    mirror.style[property]=style[property];
  Object.assign(mirror.style,{position:'fixed',visibility:'hidden',display:'block',boxSizing:'border-box',width:node.clientWidth+'px',left:'0',top:'0'});
  return mirror;
}
function fieldRect(mirror,value,start,end){
  mirror.textContent=value+'\u200b';
  document.body.append(mirror);
  try{
    const range=document.createRange();
    range.setStart(mirror.firstChild,start);
    range.setEnd(mirror.firstChild,end);
    return range.getBoundingClientRect();
  }finally{
    mirror.remove();
    mirror.textContent='';
  }
}
