import {spawn} from "node:child_process";
import {mkdtemp,readFile,readdir,rm,stat,writeFile} from "node:fs/promises";
import {join} from "node:path";
import {tmpdir} from "node:os";
import {setTimeout as delay} from "node:timers/promises";
const [url,fixture,dest,marker]=process.argv.slice(2);
const chrome=process.env.CHROME_BIN||"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const profile=await mkdtemp(join(tmpdir(),"jwvd-offline-mp3-"));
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
 await poll(()=>evaluate("document.readyState==='complete' && document.querySelector('#localList')"));
 await poll(()=>evaluate("!!navigator.serviceWorker.controller"));
 await evaluate("document.getElementById('mp3prepareLocal').click();true");
 await poll(()=>evaluate("document.getElementById('mp3status').textContent.includes('préparé')"));
 await writeFile(marker,"ready");
 await poll(async()=>await readFile(marker+".stopped","utf8"));
 await send("Network.enable");
 await send("Network.emulateNetworkConditions",{offline:true,latency:0,downloadThroughput:0,uploadThroughput:0});
 await send("Page.reload");
 await poll(()=>evaluate("document.readyState==='complete' && !!document.querySelector('#mp3convertLocal')"));
 for(const rate of [96,128,192]){
  const {root}=await send("DOM.getDocument");
  const {nodeId}=await send("DOM.querySelector",{nodeId:root.nodeId,selector:"#mp3file"});
  await send("DOM.setFileInputFiles",{nodeId,files:[fixture]});
  await evaluate("document.getElementById('mp3bitrate').value='"+rate+"';document.getElementById('mp3convertLocal').click();true");
  await poll(()=>evaluate("document.getElementById('mp3status').textContent.includes('MP3 prêt, conversion locale')"),35);
  const duration=await poll(()=>evaluate("Number.isFinite(document.getElementById('mp3result').duration)&&document.getElementById('mp3result').duration>0?document.getElementById('mp3result').duration:0"));
  if(Math.abs(duration-2)>.15)throw Error('offline duration '+duration);
  await evaluate("document.getElementById('mp3save').click();true");
  const file=await poll(async()=>(await readdir(dest)).find(x=>x.endsWith('.mp3')&&!x.startsWith('rate-')));
  if(!(await stat(join(dest,file))).size)throw Error('empty local export');
  const {rename}=await import('node:fs/promises');await rename(join(dest,file),join(dest,'rate-'+rate+'.mp3'));
  await evaluate("document.getElementById('mp3keepLocal').click();true");
  await poll(()=>evaluate("document.getElementById('mp3status').textContent.includes('conservé hors ligne')"));
  console.log('PASS offline browser MP3 '+rate+' kb/s, actual media metadata, export and save to library; server stopped');
 }
 await send("Page.reload");
 await poll(()=>evaluate("document.readyState==='complete' && document.querySelectorAll('#localList article').length===3"));
 console.log('PASS 3 generated MP3s restored in local library after offline reload');
}finally{
 if(ws)ws.close();
 if(proc.exitCode===null){proc.kill();await Promise.race([new Promise(r=>proc.once("exit",r)),delay(2000)])}
 await rm(profile,{recursive:true,force:true});
}
