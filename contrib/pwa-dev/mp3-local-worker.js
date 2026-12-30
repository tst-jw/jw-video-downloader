'use strict';
/* Optional encoder, explicitly prepared and hash-checked by the local PWA. */
importScripts('/vendor/lame.min.js');
onmessage=e=>{
 try{
  const {channels,sampleRate,bitrate}=e.data;
  if(![96,128,192].includes(bitrate)||![1,2].includes(channels.length)||sampleRate!==44100||!channels[0].length||channels[0].length>44100*120||channels.some(c=>c.length!==channels[0].length))throw Error('Paramètres audio non pris en charge');
  const enc=new lamejs.Mp3Encoder(channels.length,sampleRate,bitrate),chunks=[];
  function pcm(source,offset,n){const a=new Int16Array(n);for(let i=0;i<n;i++){const f=Math.max(-1,Math.min(1,source[offset+i]||0));a[i]=f<0?f*32768:f*32767}return a}
  for(let offset=0;offset<channels[0].length;offset+=1152){const n=Math.min(1152,channels[0].length-offset);
   const l=pcm(channels[0],offset,n),r=channels.length===2?pcm(channels[1],offset,n):null;
   const b=r?enc.encodeBuffer(l,r):enc.encodeBuffer(l);if(b.length)chunks.push(new Uint8Array(b));
  }
  const end=enc.flush();if(end.length)chunks.push(new Uint8Array(end));
  const blob=new Blob(chunks,{type:'audio/mpeg'});if(!blob.size)throw Error('Encodeur vide');postMessage({blob});
 }catch(e){postMessage({error:String(e.message||e)})}
};
