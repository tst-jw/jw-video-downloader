import {spawn} from "node:child_process";
import {mkdtemp,readFile,readdir,rm,stat} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {setTimeout as delay} from "node:timers/promises";
const [url,fixture,dest,mp3,srt]=process.argv.slice(2);
const chrome=process.env.CHROME_BIN||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const profile=await mkdtemp(join(tmpdir(),"jwvd-offline-browser-"));
const proc=spawn(chrome,["--headless=new","--no-first-run","--no-default-browser-check",
  "--disable-background-networking","--disable-sync","--disable-component-update",
  "--remote-debugging-address=127.0.0.1","--remote-debugging-port=0","--user-data-dir="+profile,"about:blank"],
  {stdio:"ignore"});
async function poll(fn,seconds=25){
 for(let i=0;i<seconds*5;i++){try{const v=await fn();if(v)return v}catch{}await delay(200)}
 throw Error("Timed out");
}
let ws;
try{
 const port=await poll(async()=>Number((await readFile(join(profile,"DevToolsActivePort"),"utf8")).split("\n")[0]));
 const target=await poll(async()=>(await (await fetch("http://127.0.0.1:"+port+"/json/list")).json()).find(x=>x.type==="page"));
 ws=new WebSocket(target.webSocketDebuggerUrl);
 await new Promise((ok,fail)=>{ws.addEventListener("open",ok,{once:true});ws.addEventListener("error",fail,{once:true})});
 let id=0;const waiting=new Map();
 ws.addEventListener("message",e=>{const m=JSON.parse(e.data);if(m.id&&waiting.has(m.id)){const [ok,fail]=waiting.get(m.id);waiting.delete(m.id);m.error?fail(Error(JSON.stringify(m.error))):ok(m.result)}});
 const send=(method,params={})=>new Promise((ok,fail)=>{const n=++id;waiting.set(n,[ok,fail]);ws.send(JSON.stringify({id:n,method,params}))});
 const evaluate=async(expression)=>{const r=await send("Runtime.evaluate",{expression,returnByValue:true,awaitPromise:true});if(r.exceptionDetails)throw Error(JSON.stringify(r.exceptionDetails));return r.result.value};
 await send("Page.enable");await send("DOM.enable");
 await send("Emulation.setDeviceMetricsOverride",{width:390,height:844,deviceScaleFactor:3,mobile:true});
 await send("Emulation.setTouchEmulationEnabled",{enabled:true,maxTouchPoints:5});
 await send("Page.setDownloadBehavior",{behavior:"allow",downloadPath:dest});
 await send("Page.navigate",{url});
 await poll(()=>evaluate("document.readyState==='complete' && document.querySelector('#localList') && document.querySelector('#media h3')"));
 await poll(()=>evaluate("!!navigator.serviceWorker.controller"));
 const {root}=await send("DOM.getDocument");
 const {nodeId}=await send("DOM.querySelector",{nodeId:root.nodeId,selector:"#localFiles"});
 await send("DOM.setFileInputFiles",{nodeId,files:[fixture,mp3,srt]});
 await evaluate("document.getElementById('localImport').click();true");
 await poll(()=>evaluate("document.getElementById('localStatus').textContent.includes('autorisé')"));
 await evaluate("document.getElementById('localConsent').checked=true;document.getElementById('localImport').click();true");
 await poll(()=>evaluate("document.querySelectorAll('#localList article').length===3"));
 console.log('PASS 1/7 consent gate and three local imports');
 await send("Network.enable");
 await send("Network.emulateNetworkConditions",{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
 await send("Page.reload");
 await poll(()=>evaluate("document.readyState==='complete' && document.querySelectorAll('#localList article').length===3"),30);
 await poll(()=>evaluate("document.getElementById('status').textContent.includes('copie hors ligne')"));
 console.log('PASS 2/7 offline full reload and 3 files restored; 3/7 cached catalogue');
 async function click(name,label){const exp="Array.from(document.querySelectorAll('#localList article')).find(x=>x.querySelector('h3').textContent==="+JSON.stringify(name)+").querySelectorAll('button')";await evaluate("Array.from("+exp+").find(x=>x.textContent==="+JSON.stringify(label)+").click();true")}
 await click('test.mp4','Ouvrir');
 const vd=await poll(()=>evaluate("document.getElementById('localVideo').duration>0?document.getElementById('localVideo').duration:0"));
 if(Math.abs(vd-2)>.15)throw Error('offline video duration');
 await click('test.mp3','Ouvrir');
 const ad=await poll(()=>evaluate("document.getElementById('localAudio').duration>0?document.getElementById('localAudio').duration:0"));
 if(Math.abs(ad-2)>.15)throw Error('offline audio duration');
 console.log('PASS 4/7 offline audio and video metadata');
 await click('test.srt','Lire');
 await poll(()=>evaluate("document.getElementById('localText').value.includes('Sous-titre synthétique')"));
 console.log('PASS 5/7 offline SRT');
 await click('test.mp3','Exporter');
 await poll(async()=>(await readdir(dest)).includes('test.mp3'));
 if(!(await readFile(join(dest,'test.mp3'))).equals(await readFile(mp3)))throw Error('export bytes differ');
 console.log('PASS 6/7 offline byte-identical MP3 export');
 await click('test.srt','Retirer');
 await poll(()=>evaluate("document.querySelectorAll('#localList article').length===2"));
 await send("Page.reload");
 await poll(()=>evaluate("document.readyState==='complete' && document.querySelectorAll('#localList article').length===2"));
 console.log('PASS 7/7 local removal persists offline; original untouched');
}finally{
 if(ws)ws.close();
 if(proc.exitCode===null){proc.kill();await Promise.race([new Promise(r=>proc.once("exit",r)),delay(2000)])}
 await rm(profile,{recursive:true,force:true});
}
