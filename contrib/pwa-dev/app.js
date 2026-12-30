'use strict';
const $=id=>document.getElementById(id);
let path=[],page=0,next=false,videos=[],categories=[],mode='catalog',seq=0;
let saved={};try{saved=JSON.parse(localStorage.getItem('jwvd-pwa-favs')||'{}')}catch{}
const token=s=>/^[A-Za-z0-9_-]{1,160}$/.test(s);
function trusted(s){try{let u=new URL(s);return u.protocol==='https:'&&!u.username&&!u.password&&(!u.port||u.port==='443')&&(u.hostname==='jw.org'||u.hostname.endsWith('.jw.org')||u.hostname==='jw-cdn.org'||u.hostname.endsWith('.jw-cdn.org'))}catch{return false}}
async function api(name,params={}){
 const key=name+'?'+new URLSearchParams(params), cacheable=['languages','category'].includes(name);
 try{const r=await fetch('/api/'+key,{cache:'no-store'});if(!r.ok)throw Error('Catalogue momentanément indisponible');const data=await r.json();if(cacheable)window.JWVDOFFLINE.remember(key,data);return data}
 catch(e){const entry=cacheable&&window.JWVDOFFLINE.cached(key);if(!entry)throw Error('Catalogue indisponible : ouvre une page déjà enregistrée ou reconnecte-toi.');return {...entry.value,offlineCopy:true}}
}
function el(tag,text,cls){const n=document.createElement(tag);if(text)n.textContent=text;if(cls)n.className=cls;return n}
function pick(files){const q=+$('quality').value;const sorted=files.filter(f=>trusted(f.url)).sort((a,b)=>(parseInt(a.label)||0)-(parseInt(b.label)||0));return sorted.filter(x=>(parseInt(x.label)||0)<=q).pop()||sorted[0]}
function link(text,url){if(!trusted(url))return null;const a=el('a',text,'action');a.href=url;a.target='_blank';a.rel='noopener noreferrer';return a}
function show(){const filter=$('search').value.toLowerCase();$('categories').replaceChildren();$('media').replaceChildren();if(mode==='catalog'){for(const c of categories){const b=el('button',c.name||c.key);b.onclick=()=>load([...path,c],0);$('categories').append(b)}}
for(const v of (mode==='favorites'?Object.values(saved):videos)){if(!String(v.title).toLowerCase().includes(filter))continue;const file=pick(v.files);if(!file)continue;
const card=el('article',null,'item');card.append(el('h3',v.title));const size=Number(file.size);card.append(el('p',file.label+(size>0?' · '+(size/1048576).toFixed(1)+' Mo':'')+(file.subtitled?' · Sous-titrée':''),'meta'));const actions=el('div',null,'buttons');const video=link('MP4 — ouvrir / télécharger',file.url);if(video)actions.append(video);const audio=el('button','MP3 — convertir un fichier local','quiet');audio.onclick=()=>{$('mp3').scrollIntoView({behavior:'smooth',block:'start'});$('mp3status').textContent='Sélectionnez un fichier local autorisé, déjà téléchargé. Aucun téléchargement automatique.'};actions.append(audio);const sub=link('Sous-titres',file.subtitle);if(sub)actions.append(sub);const fav=el('button',saved[v.id]?'★':'☆','quiet');fav.setAttribute('aria-label',saved[v.id]?'Retirer des favoris':'Ajouter aux favoris');fav.onclick=()=>{if(saved[v.id])delete saved[v.id];else saved[v.id]=v;try{localStorage.setItem('jwvd-pwa-favs',JSON.stringify(saved))}catch{}show()};actions.append(fav);card.append(actions);$('media').append(card)}
$('next').hidden=mode!=='catalog'||!next;$('back').disabled=path.length<2||mode!=='catalog';}
async function load(p,pg){const id=++seq;mode='catalog';$('status').textContent='Chargement…';try{const data=await api('category',{lang:$('lang').value,key:p[p.length-1].key,page:pg});if(id!==seq)return;path=p;page=pg;next=data.next;categories=data.categories;videos=data.media;$('heading').textContent=data.name;$('status').textContent=videos.length+' vidéo(s) affichée(s) · page '+(pg+1)+(data.offlineCopy?' · copie hors ligne (peut être ancienne)':'');show()}catch(e){if(id===seq)$('status').textContent=e.message}}
function root(){load([{key:'VideoOnDemand',name:'Vidéos'}],0)}
$('root').onclick=root;$('catalog').onclick=()=>path.length?load(path,page):root();$('lang').onchange=root;$('quality').onchange=show;$('search').oninput=show;$('back').onclick=()=>load(path.slice(0,-1),0);$('next').onclick=()=>load(path,page+1);
$('favorites').onclick=()=>{++seq;mode='favorites';$('heading').textContent='Favoris';$('status').textContent=Object.keys(saved).length+' favori(s) enregistré(s) sur cet appareil';show()};
$('open').onclick=async()=>{const id=++seq;let key=$('finder').value.trim(),lang=$('lang').value;try{if(key.startsWith('https://')){if(!trusted(key))throw Error('Lien non autorisé');const u=new URL(key);if(!u.hostname.endsWith('jw.org'))throw Error('Utilise un lien de partage JW.org');lang=u.searchParams.get('wtlocale')||lang;key=u.searchParams.get('lank')||''}if(!token(key)||!token(lang))throw Error('Identifiant vidéo invalide');$('status').textContent='Chargement…';const data=await api('media',{lang,key});if(id!==seq)return;mode='catalog';path=[];next=false;categories=[];videos=data.media;$('heading').textContent='Lien vidéo';$('status').textContent=videos.length+' résultat(s)';show()}catch(e){$('status').textContent=e.message}};
$('install').onclick=()=>{$('status').textContent='Sur iPhone : Safari → Partager → Sur l’écran d’accueil → active Ouvrir comme app web → Ajouter. Maintiens Tailscale connecté pour accéder à la version privée.'};
api('languages').then(d=>{const current=$('lang').value;const list=d.languages.filter(x=>x.code&&x.name).sort((a,b)=>a.name.localeCompare(b.name));$('lang').replaceChildren(...list.map(x=>{const o=el('option',x.name);o.value=x.code;return o}));$('lang').value=current}).catch(()=>{});
if('serviceWorker'in navigator)navigator.serviceWorker.register('/sw.js').catch(()=>{});
root();
let previewUrl=null;
function resetPreview(){const player=$('audioPreview');player.pause();player.removeAttribute('src');player.load();player.hidden=true;if(previewUrl){URL.revokeObjectURL(previewUrl);previewUrl=null}$('audioInfo').textContent=''}
$('audiofile').addEventListener('change',()=>{resetPreview();const f=$('audiofile').files[0];if(!f)return;const player=$('audioPreview');$('audioInfo').textContent=(f.size/1048576).toFixed(2)+' Mio · lecture locale';if(f.size>25*1024*1024){$('audioInfo').textContent+=' · dépasse la limite de 25 Mio';return}previewUrl=URL.createObjectURL(f);player.src=previewUrl;player.hidden=false});
$('audioPreview').addEventListener('loadedmetadata',()=>{const p=$('audioPreview');if(!previewUrl||p.currentSrc!==previewUrl)return;const d=p.duration;if(Number.isFinite(d)){$('audioInfo').textContent='Durée : '+Math.floor(d/60)+' min '+Math.floor(d%60)+' s · lecture locale'+(d>600?' · dépasse la limite de 10 min':'')}});
$('audioPreview').addEventListener('error',()=>{if(!previewUrl)return;$('audioPreview').hidden=true;$('audioInfo').textContent='Aperçu indisponible sur ce navigateur. Tu peux toujours tenter une transcription.'});
window.addEventListener('pagehide',e=>{if(!e.persisted)resetPreview()});
let transcription=null,sourceFilename='';
function exportName(source,lang,ext,suffix=''){const base=String(source||'transcription').replace(/\.[^.]*$/,'').normalize('NFC').replace(/[^\p{L}\p{N}_ -]/gu,'_').replace(/^[ _-]+|[ _-]+$/g,'').slice(0,70)||'transcription';const code=/^[a-z]{2,3}$/.test(lang||'')?'-'+lang:'';return base+code+suffix+'.'+ext}
function downloadText(name,text,type='text/plain;charset=utf-8',forceDownload=false){const blob=new Blob([text],{type});if(!forceDownload&&$('exportMode').value==='share'){try{const file=new File([blob],name,{type});if(!navigator.share||!navigator.canShare?.({files:[file]})){$('wstatus').textContent='Partage de fichier indisponible : choisis Télécharger.';return}navigator.share({files:[file]}).catch(e=>{if(e.name!=='AbortError')$('wstatus').textContent='Partage impossible : choisis Télécharger.'});return}catch{$('wstatus').textContent='Partage impossible : choisis Télécharger.';return}}const url=URL.createObjectURL(blob);const a=document.createElement('a');a.href=url;a.download=name;document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),30000)}
if(typeof navigator.share==='function'&&typeof navigator.canShare==='function')$('exportModeLabel').hidden=false;
$('saveTxt').onclick=()=>transcription&&downloadText(exportName(sourceFilename,transcription.language,'txt',''),transcription.text);$('saveTimed').onclick=()=>transcription&&typeof transcription.timedText==='string'&&downloadText(exportName(sourceFilename,transcription.language,'txt','-minutee'),transcription.timedText);$('saveSrt').onclick=()=>transcription&&downloadText(exportName(sourceFilename,transcription.language,'srt',''),transcription.srt);$('saveVtt').onclick=()=>transcription&&transcription.vtt&&downloadText(exportName(sourceFilename,transcription.language,'vtt',''),transcription.vtt);$('saveJson').onclick=()=>{if(transcription&&Array.isArray(transcription.segments))downloadText(exportName(sourceFilename,transcription.language,'json',''),JSON.stringify({schemaVersion:1,language:transcription.language,durationMs:Math.round(transcription.duration*1000),mode:transcription.mode,languageAuto:transcription.languageAuto,languageProbability:transcription.languageProbability,text:transcription.text,segments:transcription.segments},null,2),'application/json;charset=utf-8')};$('copyText').onclick=async()=>{if(transcription)try{await navigator.clipboard.writeText(transcription.text);$('wstatus').textContent='Texte copié.'}catch{$('wtext').select()}};
function updateWhisperProgress(p){const bar=$('wprogress');bar.hidden=false;const phases={preparation:'Préparation du fichier…',model:'Chargement du modèle local…',transcription:'Transcription…',finalisation:'Finalisation des sous-titres…'};if(p&&Number.isFinite(p.percent)){bar.value=p.percent;$('wstatus').textContent=(phases[p.phase]||'Traitement…')+' '+p.percent+' %'}else{bar.removeAttribute('value');$('wstatus').textContent=phases[p?.phase]||'Whisper transcrit sur le VPS…'}}
let activeJob=null,polling=false;
try{activeJob=localStorage.getItem('jwvd-whisper-job')}catch{}
function remember(key){activeJob=key;if(!key)sourceFilename='';try{if(key)localStorage.setItem('jwvd-whisper-job',key);else localStorage.removeItem('jwvd-whisper-job')}catch{}$('resumeW').hidden=!key}
function clearView() {$('wprogress').hidden=true;transcription=null;$('wtext').value='';$('wtext').hidden=true;$('wdownloads').hidden=true}
async function followJob(key){if(polling)return;polling=true;$('transcribe').disabled=true;$('resumeW').disabled=true;remember(key);$('cancelW').hidden=false;$('cancelW').disabled=false;$('wstatus').textContent='Whisper transcrit sur le VPS…';try{for(let i=0;i<150;i++){let s;try{s=await api('whisper/status',{job:key})}catch{$('wstatus').textContent='Connexion interrompue. Reprise automatique…';await new Promise(r=>setTimeout(r,5000));continue}if(s.state==='cancelled'){remember(null);clearView();$('wstatus').textContent='Transcription annulée.';return}if(s.state==='missing'||s.state==='error'){remember(null);clearView();$('wstatus').textContent=s.error||'Résultat expiré ou effacé.';return}if(s.state==='done'){$('wprogress').hidden=false;$('wprogress').value=100;transcription=s.result;$('wtext').value=transcription.text;$('wtext').hidden=false;$('wdownloads').hidden=false;$('saveTimed').hidden=typeof transcription.timedText!=='string';$('saveJson').hidden=!Array.isArray(transcription.segments);$('wstatus').textContent=transcription.noSpeech?'Aucune parole détectée.':'Transcription terminée · '+transcription.language+(transcription.languageAuto&&Number.isFinite(transcription.languageProbability)?' · langue détectée '+Math.round(transcription.languageProbability*100)+' % (pas une mesure de précision du texte)':'');return}if(!$('cancelW').disabled)updateWhisperProgress(s.progress);await new Promise(r=>setTimeout(r,5000))}$('wstatus').textContent='Suivi interrompu. Appuie sur Reprendre pour récupérer le résultat.'}finally{$('cancelW').hidden=true;polling=false;$('transcribe').disabled=false;$('resumeW').disabled=false}}
$('cancelW').onclick=async()=>{if(!activeJob)return;$('cancelW').disabled=true;try{const r=await fetch('/api/whisper/cancel?job='+encodeURIComponent(activeJob),{method:'POST',headers:{'Content-Type':'application/octet-stream','X-JWVD-Client':'pwa'},body:new Uint8Array()});if(!r.ok)throw Error('Annulation non confirmée');$('wstatus').textContent='Arrêt demandé, confirmation en cours…'}catch(e){$('cancelW').disabled=false;$('wstatus').textContent=e.message;}};
$('resumeW').onclick=()=>activeJob&&followJob(activeJob);
$('forgetW').onclick=async()=>{if(!activeJob)return;try{const r=await fetch('/api/whisper/forget?job='+encodeURIComponent(activeJob),{method:'POST',headers:{'Content-Type':'application/octet-stream','X-JWVD-Client':'pwa'},body:new Uint8Array()});if(!r.ok)throw Error('Effacement serveur non confirmé');remember(null);clearView();$('wstatus').textContent='Résultat effacé.'}catch(e){$('wstatus').textContent=e.message+' — réessaie quand tu es connecté.'}};
$('transcribe').onclick=async()=>{if(polling)return;const f=$('audiofile').files[0];if(!f||!f.size||f.size>25*1024*1024){$('wstatus').textContent='Choisis un fichier de 25 Mio maximum.';return}$('transcribe').disabled=true;clearView();$('wprogress').hidden=false;$('wprogress').removeAttribute('value');$('wstatus').textContent='Envoi du fichier…';try{const r=await fetch('/api/whisper?lang='+encodeURIComponent($('wlang').value)+'&mode='+encodeURIComponent($('wmode').value),{method:'POST',headers:{'Content-Type':'application/octet-stream','X-JWVD-Client':'pwa'},body:f});const j=await r.json();if(!r.ok)throw Error(j.error||'Envoi impossible');sourceFilename=f.name;remember(j.job);await followJob(j.job)}catch(e){$('wstatus').textContent=e.message}finally{$('transcribe').disabled=false}};
if(activeJob){$('resumeW').hidden=false;followJob(activeJob)}window.addEventListener('online',()=>{if(activeJob&&!transcription&&!polling)followJob(activeJob)});

$('whisperNav').onclick=()=>$('whisper').scrollIntoView({behavior:'smooth',block:'start'});

let qaPreviewUrl=null,qaPreviewPlayed=false;
$('qaPreviewLoad').onclick=async()=>{const btn=$('qaPreviewLoad'),a=$('qaPreview');btn.disabled=true;qaPreviewPlayed=false;a.pause();if(qaPreviewUrl)URL.revokeObjectURL(qaPreviewUrl);qaPreviewUrl=null;a.hidden=true;$('qaPreviewStatus').textContent='Préparation de l’échantillon vocal…';try{const r=await fetch('/qa-preview.m4a');if(!r.ok)throw Error('Échantillon indisponible');qaPreviewUrl=URL.createObjectURL(await r.blob());a.src=qaPreviewUrl;a.hidden=false;$('qaPreviewStatus').textContent='Appuie sur Lecture, puis valide ton appareil.'}catch(e){$('qaPreviewStatus').textContent=e.message}finally{btn.disabled=false}};
$('qaPreview').addEventListener('timeupdate',()=>{if(qaPreviewUrl&&$('qaPreview').currentSrc===qaPreviewUrl&&$('qaPreview').currentTime>0.25){qaPreviewPlayed=true;$('qaPreviewStatus').textContent='Lecture audio locale réussie. Tu peux valider ton appareil.'}});
$('qaPreview').addEventListener('error',()=>{$('qaPreviewStatus').textContent='Impossible de lire le fichier sur ce navigateur.'});
window.addEventListener('pagehide',e=>{if(!e.persisted&&qaPreviewUrl)URL.revokeObjectURL(qaPreviewUrl)});
const qaExportClicks=new Set();
const qaExportSamples={qaTxt:['jwvd-test-fr.txt','Essai de transcription.'],qaTimed:['jwvd-test-fr-minutee.txt','[00:00:00] Essai de transcription.'],qaSrt:['jwvd-test-fr.srt','1\n00:00:00,000 --> 00:00:02,000\nEssai de transcription.\n'],qaVtt:['jwvd-test-fr.vtt','WEBVTT\n\n00:00:00.000 --> 00:00:02.000\nEssai de transcription.\n'],qaJson:['jwvd-test-fr.json',JSON.stringify({schemaVersion:1,language:'fr',segments:[{startMs:0,endMs:2000,text:'Essai de transcription.'}]},null,2),'application/json;charset=utf-8']};
for(const [id,args] of Object.entries(qaExportSamples)){$(id).onclick=()=>{downloadText(args[0],args[1],args[2],true);qaExportClicks.add(id);$('qaExportsConfirmed').disabled=qaExportClicks.size!==5;$('qaExportStatus').textContent=qaExportClicks.size+'/5 téléchargements demandés. Confirme les fichiers uniquement s’ils sont réellement présents.'}}
async function runDeviceCheck(){const out=$('deviceCheckStatus');$('deviceCheck').disabled=true;out.textContent='Vérification en cours…';try{let storage=false;try{localStorage.setItem('jwvd-check','1');storage=localStorage.getItem('jwvd-check')==='1';localStorage.removeItem('jwvd-check')}catch{};let sw=false;try{sw=!!(navigator.serviceWorker&&await navigator.serviceWorker.getRegistration())}catch{};let manifest=false;try{const m=await (await fetch('/manifest.webmanifest',{cache:'no-store'})).json();manifest=m.display==='standalone'&&m.icons.length>=2}catch{};let catalogue=false;try{const data=await api('category',{lang:$('lang').value,key:'VideoOnDemand'});catalogue=!data.offlineCopy&&data.categories.length>0}catch{};const md=modeDiagnostics();const checks={secure:window.isSecureContext===true,iphone:/iPhone/.test(navigator.userAgent),standalone:md.modeStandaloneMedia||md.modeStandaloneLegacy,storage,serviceWorker:sw,manifest,catalogue,confirmedReal:$('deviceReal').checked};const r=await fetch('/api/pwa-check',{method:'POST',headers:{'Content-Type':'application/json','X-JWVD-Client':'pwa'},body:JSON.stringify({...checks,...md,audioPreview:qaPreviewPlayed,exportsConfirmed:qaExportClicks.size===5&&$('qaExportsConfirmed').checked})});if(!r.ok)throw Error('Enregistrement impossible');const j=await r.json();out.textContent=j.complete?'Validation iPhone enregistrée : 8/8.'+(j.audioPreview?' Lecture audio validée.':' Consulte le résultat audio déjà enregistré.'):'Contrôle enregistré : '+j.passed+'/8. '+(!checks.standalone?'Il manque le mode application : dans Safari, ajoute à l’écran d’accueil avec Ouvrir comme app web activé, puis ouvre l’icône.':'Vérifie les autres contrôles puis relance.');}catch(e){out.textContent=e.message}finally{$('deviceCheck').disabled=false}}
function modeDiagnostics(){return {modeStandaloneMedia:matchMedia('(display-mode: standalone)').matches,modeStandaloneLegacy:navigator.standalone===true,modeLegacyPresent:typeof navigator.standalone==='boolean'}}
function showInstallState(){const md=modeDiagnostics();$('modeDiagnostic').textContent='Mode détecté : '+(md.modeStandaloneMedia||md.modeStandaloneLegacy?'app web autonome':'navigateur')+' (écran autonome : '+(md.modeStandaloneMedia?'oui':'non')+' · iOS standalone : '+(md.modeLegacyPresent?(md.modeStandaloneLegacy?'oui':'non'):'non disponible')+').';const standalone=matchMedia('(display-mode: standalone)').matches||navigator.standalone===true;$('installState').textContent=standalone?'Mode application détecté. Lance les huit contrôles.':'Dernier contrôle : pour ouvrir en mode application, utilise Safari → Partager → Sur l’écran d’accueil → active Ouvrir comme app web → Ajouter, puis ouvre l’icône ajoutée.';}
showInstallState();window.addEventListener('pageshow',showInstallState);
fetch('/api/pwa-check/proofs').then(r=>r.json()).then(j=>{if(j.audio?.audioPreview===true)$('qaPreviewStatus').textContent='Test audio déjà enregistré. Inutile de le répéter : valide le mode application.';if(j.exports?.exportsConfirmed===true)$('qaExportStatus').textContent='Exports déjà confirmés. Inutile de les répéter.'}).catch(()=>{});
$('deviceCheck').onclick=runDeviceCheck;

if(/iPhone/.test(navigator.userAgent)||navigator.standalone===true){$('iphoneCheckShortcut').hidden=false;$('iphoneCheckShortcut').onclick=()=>$('validation').scrollIntoView({behavior:'smooth',block:'start'});}

let mp3URL=null,mp3Blob=null,mp3Name='',mp3Busy=false;
function clearMP3(){
 const player=$('mp3result');player.pause();player.removeAttribute('src');player.load();player.hidden=true;
 if(mp3URL)URL.revokeObjectURL(mp3URL);mp3URL=null;mp3Blob=null;$('mp3save').hidden=true;$('mp3keepLocal').hidden=true;
}
$('mp3Nav').onclick=()=>$('mp3').scrollIntoView({behavior:'smooth',block:'start'});
$('mp3file').onchange=()=>{clearMP3();$('mp3status').textContent=''};
$('mp3convert').onclick=async()=>{
 if(mp3Busy)return;
 const f=$('mp3file').files[0],bitrate=$('mp3bitrate').value;
 if(!f||!f.size||f.size>25*1024*1024){$('mp3status').textContent='Choisis un fichier de 25 Mio maximum.';return}
 clearMP3();mp3Busy=true;$('mp3file').disabled=true;$('mp3convert').disabled=true;$('mp3progress').hidden=false;
 $('mp3status').textContent='Envoi et conversion en cours…';
 try{
  const r=await fetch('/api/mp3?bitrate='+encodeURIComponent(bitrate),{method:'POST',headers:{'Content-Type':'application/octet-stream','X-JWVD-Client':'pwa'},body:f});
  if(!r.ok){const j=await r.json();throw Error(j.error||'Conversion impossible')}
  const b=await r.blob();if(!b.size||b.type!=='audio/mpeg')throw Error('Résultat MP3 invalide');
  mp3Blob=b;mp3URL=URL.createObjectURL(b);mp3Name=exportName(f.name,'','mp3','-'+bitrate+'k');$('mp3result').src=mp3URL;$('mp3result').hidden=false;$('mp3save').hidden=false;$('mp3keepLocal').hidden=false;
  $('mp3status').textContent='MP3 prêt · '+(b.size/1048576).toFixed(2)+' Mio.';
 }catch(e){$('mp3status').textContent=e.message}
 finally{mp3Busy=false;$('mp3file').disabled=false;$('mp3convert').disabled=false;$('mp3progress').hidden=true}
};
const MP3_LOCAL_URL='/vendor/lame.min.js',MP3_LOCAL_CACHE='jwvd-optional-mp3-v1',MP3_LOCAL_SHA='15d285e2587b3bdbfd18a68de6ce07cc074f7480a82c3815da2dc1c348ec6df4';
async function verifyEncoder(response){
 if(!response||!response.ok)throw Error('Encodeur local DEV non configuré sur ce serveur.');
 const bytes=await response.clone().arrayBuffer();
 if(bytes.byteLength!==156043)throw Error('Encodeur local invalide');
 const hash=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))).map(x=>x.toString(16).padStart(2,'0')).join('');
 if(hash!==MP3_LOCAL_SHA)throw Error('Empreinte de l’encodeur incorrecte');
}
$('mp3prepareLocal').onclick=async()=>{
 if(mp3Busy)return;$('mp3prepareLocal').disabled=true;
 try{
  if(!navigator.serviceWorker.controller)throw Error('Recharge la PWA après sa première installation puis réessaie.');
  const r=await fetch(MP3_LOCAL_URL,{cache:'no-store'});await verifyEncoder(r);
  const c=await caches.open(MP3_LOCAL_CACHE);await c.put(MP3_LOCAL_URL,r);
  $('mp3status').textContent='Encodeur local préparé. Tu peux couper Internet.';
 }catch(e){$('mp3status').textContent=e.message}finally{$('mp3prepareLocal').disabled=false}
};
async function mediaDuration(file){
 const url=URL.createObjectURL(file),a=document.createElement('audio');a.preload='metadata';
 try{return await new Promise((ok,no)=>{
  const t=setTimeout(()=>no(Error('Métadonnées audio indisponibles')),8000);
  a.onloadedmetadata=()=>{clearTimeout(t);ok(a.duration)};
  a.onerror=()=>{clearTimeout(t);no(Error('Format non lisible par ce navigateur'))};
  a.src=url;a.load();
 })}finally{a.removeAttribute('src');a.load();URL.revokeObjectURL(url)}
}
$('mp3convertLocal').onclick=async()=>{
 if(mp3Busy)return;
 const f=$('mp3file').files[0],bitrate=Number($('mp3bitrate').value);
 if(!f||!f.size||f.size>10*1024*1024){$('mp3status').textContent='Mode local : choisis un fichier de 10 Mio maximum.';return}
 clearMP3();mp3Busy=true;for(const id of ['mp3file','mp3convert','mp3convertLocal','mp3prepareLocal'])$(id).disabled=true;
 $('mp3progress').hidden=false;$('mp3status').textContent='Décodage sur cet appareil…';let worker;
 try{
  if(!navigator.serviceWorker.controller)throw Error('Recharge la PWA après sa première installation.');
  await verifyEncoder(await (await caches.open(MP3_LOCAL_CACHE)).match(MP3_LOCAL_URL));
  const duration=await mediaDuration(f);if(!Number.isFinite(duration)||duration<=0||duration>120)throw Error('Mode local : durée limitée à 2 minutes.');
  const AC=window.OfflineAudioContext||window.webkitOfflineAudioContext;if(!AC)throw Error('Décodage local indisponible sur ce navigateur.');
  const ctx=new AC(1,1,44100),decoded=await ctx.decodeAudioData(await f.arrayBuffer());
  if(![1,2].includes(decoded.numberOfChannels)||decoded.length>44100*120)throw Error('Mode local : mono/stéréo, 2 minutes maximum.');
  const channels=Array.from({length:decoded.numberOfChannels},(_,i)=>new Float32Array(decoded.getChannelData(i)));
  $('mp3status').textContent='Encodage local sans Internet…';
  worker=new Worker('/mp3-local-worker.js');
  const blob=await new Promise((ok,no)=>{
   const timeout=setTimeout(()=>no(Error('Délai d’encodage dépassé')),90000);
   worker.onmessage=e=>{clearTimeout(timeout);e.data.error?no(Error(e.data.error)):ok(e.data.blob)};
   worker.onerror=()=>{clearTimeout(timeout);no(Error('Encodeur local indisponible'))};
   worker.postMessage({channels,sampleRate:decoded.sampleRate,bitrate},channels.map(x=>x.buffer));
  });
  if(!blob?.size||blob.type!=='audio/mpeg')throw Error('Résultat local invalide');
  mp3Blob=blob;mp3URL=URL.createObjectURL(blob);mp3Name=exportName(f.name,'','mp3','-local-'+bitrate+'k');$('mp3result').src=mp3URL;$('mp3result').hidden=false;$('mp3save').hidden=false;$('mp3keepLocal').hidden=false;
  $('mp3status').textContent='MP3 prêt, conversion locale · '+(blob.size/1048576).toFixed(2)+' Mio.';
 }catch(e){$('mp3status').textContent=e.message}
 finally{if(worker)worker.terminate();mp3Busy=false;for(const id of ['mp3file','mp3convert','mp3convertLocal','mp3prepareLocal'])$(id).disabled=false;$('mp3progress').hidden=true}
};
$('mp3keepLocal').onclick=async()=>{if(!mp3Blob)return;const b=mp3Blob,name=mp3Name;$('mp3keepLocal').disabled=true;try{await window.JWVDOFFLINE.saveGenerated(b,name);$('mp3status').textContent='MP3 conservé hors ligne dans la bibliothèque.'}catch(e){$('mp3status').textContent=e.message}finally{$('mp3keepLocal').disabled=false}};
$('mp3save').onclick=()=>{if(!mp3URL)return;const a=el('a');a.href=mp3URL;a.download=mp3Name;document.body.append(a);a.click();a.remove()};
window.addEventListener('pagehide',e=>{if(!e.persisted)clearMP3()});
