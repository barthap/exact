function rangeFrame(id,start,end,key){
  return focusById(id,key,node=>{
    if(node.selectionStart==null||node.type==='password'||!node.getClientRects().length||
       start<0||end<start||end>node.value.length)return;
    let rect;
    if(node.createValueRange){
      rect=node.createValueRange(start,end).getBoundingClientRect();
    }else{
      const mirror=fieldMirror(node),box=node.getBoundingClientRect();
      mirror.style.left=box.x+node.clientLeft-node.scrollLeft+'px';
      mirror.style.top=box.y+node.clientTop-node.scrollTop+'px';
      rect=fieldRect(mirror,node.value,start,end);
    }
    return [rect.x,rect.y,rect.width,rect.height,!node.createValueRange,false];
  })??[0,0,0,0,false,true];
}
