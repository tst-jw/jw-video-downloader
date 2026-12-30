'use strict';
/* Explicit, local-only storage. No media URL downloads or uploads in this module. */
(() => {
 const $=id=>document.getElementById(id);
 const DB='jwvd-local-media-v1', MAX_FILE=100*1024*1024, MAX_TOTAL=300*1024*1024, MAX_TEXT=2*1024*1024;
 const TYPES={mp4:'video/mp4',m4v:'video/mp4',webm:'video/webm',mov:'video/quicktime',mp3:'audio/mpeg',m4a:'audio/mp4',wav:'audio/wav',ogg:'audio/ogg',srt:'text/plain',vtt:'text/vtt',txt:'text/plain'};
 let dbPromise, currentURL, currentId=null, busy=false;
 function db(){if(!dbPromise)dbPromise=new Promise((resolve,reject)=>{
  if(!('indexedDB' in window)){reject(Error('Stockage local indisponible'));return}
  const req=indexedDB.open(DB,1);
  req.onupgradeneeded=()=>req.result.createObjectStore('files',{keyPath:'id',autoIncrement:true});
  req.onsuccess=()=>{req.result.onversionchange=()=>{req.result.close();dbPromise=null};resolve(req.result)};
  req.onerror=()=>{dbPromise=null;reject(req.error)};
 });return dbPromise}
 async function all(){const d=await db();return new Promise((ok,no)=>{const r=d.transaction('files','readonly').objectStore('files').getAll();r.onsuccess=()=>ok(r.result);r.onerror=()=>no(r.error)})}
 async function add(file){
  const ext=file.name.split('.').pop().toLowerCase(),type=TYPES[ext];
  if(!type||!file.size||file.size>(type.startsWith('text/')?MAX_TEXT:MAX_FILE))throw Error('Format ou taille non autorisés : '+file.name);
  const item={name:file.name.replace(/[\u0000-\u001f]/g,'').slice(0,200),type,size:file.size,blob:new Blob([file],{type}),added:Date.now()};
  const d=await db();return new Promise((ok,no)=>{
   const tx=d.transaction('files','readwrite'),s=tx.objectStore('files');let why;
   const r=s.getAll();r.onsuccess=()=>{
    if(r.result.length>=100||r.result.reduce((a,x)=>a+x.size,0)+item.size>MAX_TOTAL){why=Error('Limite locale : 100 fichiers ou 300 Mio');tx.abort();return}
    if(r.result.some(x=>x.name===item.name&&x.size===item.size)){why=Error('Un fichier de ce nom et de cette taille est déjà enregistré');tx.abort();return}
    s.add(item);
   };
   tx.oncomplete=()=>ok();tx.onabort=()=>no(why||tx.error||Error('Stockage refusé'));tx.onerror=()=>{};
  })
 }
 async function remove(id){const d=await db();return new Promise((ok,no)=>{const t=d.transaction('files','readwrite');t.objectStore('files').delete(id);t.oncomplete=ok;t.onabort=()=>no(t.error)})}
 const metaKey='jwvd-offline-catalog-v1';
 function meta(){try{return JSON.parse(localStorage.getItem(metaKey)||'[]')}catch{return []}}
 function remember(key,value){try{
  const entries=meta().filter(x=>x.key!==key);entries.unshift({key,value,date:Date.now()});while(entries.length>12||JSON.stringify(entries).length>750000)entries.pop();
  localStorage.setItem(metaKey,JSON.stringify(entries));
 }catch{}}
 function cached(key){return meta().find(x=>x.key===key)||null}
 window.JWVDOFFLINE={remember,cached,async saveGenerated(blob,name){await add(new File([blob],name,{type:blob.type}));await render()}};
 function stop(){for(const id of ['localVideo','localAudio']){const p=$(id);p.pause();p.removeAttribute('src');p.load();p.hidden=true}if(currentURL){URL.revokeObjectURL(currentURL);currentURL=null}currentId=null;$('localText').hidden=true;$('localText').value=''}
 function status(s){$('localStatus').textContent=s}
 async function play(item){
  stop();currentId=item.id;
  if(item.type.startsWith('text/')){const text=await item.blob.text();if(currentId===item.id){$('localText').value=text;$('localText').hidden=false}return}
  currentURL=URL.createObjectURL(item.blob);const p=$(item.type.startsWith('video/')?'localVideo':'localAudio');p.src=currentURL;p.hidden=false;
 }
 function save(item){const url=URL.createObjectURL(item.blob),a=document.createElement('a');a.href=url;a.download=item.name;document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),60000)}
 async function render(){
  const rows=await all(),list=$('localList');list.replaceChildren();let total=0;
  for(const item of rows){total+=item.size;const row=document.createElement('article');row.className='item';
   const title=document.createElement('h3');title.textContent=item.name;row.append(title);
   const detail=document.createElement('p');detail.className='meta';detail.textContent=(item.size/1048576).toFixed(2)+' Mio · enregistré sur cet appareil';row.append(detail);
   const actions=document.createElement('div');actions.className='buttons';
   for(const [label,action] of [[item.type.startsWith('text/')?'Lire':'Ouvrir',()=>play(item)],['Exporter',()=>save(item)],['Retirer',async()=>{if(currentId===item.id)stop();await remove(item.id);await render();status('Copie locale retirée. Le fichier d’origine est inchangé.')}]]){
    const b=document.createElement('button');b.textContent=label;b.className='quiet';b.onclick=async()=>{try{await action()}catch(e){status(e.message)}};actions.append(b);
   }row.append(actions);list.append(row);
  }
  $('localUsage').textContent=rows.length+' fichier(s) · '+(total/1048576).toFixed(1)+' / 300 Mio';
  if(!rows.length){const p=document.createElement('p');p.className='meta';p.textContent='Aucun fichier enregistré sur cet appareil.';list.append(p)}
 }
 $('localNav').onclick=()=>$('localLibrary').scrollIntoView({behavior:'smooth',block:'start'});
 $('localImport').onclick=async()=>{
  if(busy)return;const files=Array.from($('localFiles').files);
  if(!files.length){status('Choisis un fichier local.');return}
  if(!$('localConsent').checked){status('Confirme que tu es autorisé à conserver ces fichiers.');return}
  busy=true;$('localImport').disabled=true;let ok=0,errors=[];
  try{for(const f of files){try{await add(f);ok++}catch(e){errors.push(e.message||'Stockage indisponible')}}await render();status(ok+' fichier(s) ajouté(s). '+errors.join(' · '));$('localFiles').value=''}
  catch(e){status(e.message)}finally{busy=false;$('localImport').disabled=false}
 };
 $('localPersist').onclick=async()=>{try{const ok=await navigator.storage?.persist?.();status(ok?'Stockage persistant accordé par le navigateur.':'Persistance non garantie : garde les originaux dans Fichiers.')}catch{status('Persistance indisponible : garde les originaux.')}};
 addEventListener('pagehide',e=>{if(!e.persisted)stop()});
 render().catch(e=>status('Stockage indisponible : '+e.message));
})();
