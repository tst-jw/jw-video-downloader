#!/usr/bin/env python3
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs, urlencode
from urllib.request import build_opener, HTTPRedirectHandler, Request
from pathlib import Path
import json,re,time,threading,mimetypes,os,hashlib
import whisper_jobs,device_report,mp3_export
from pwa_config import settings
PORT,ORIGIN,LOCAL_ORIGIN=settings()
BASE="https://b.jw-cdn.org/apis/mediator/v1"
ROOT=Path(__file__).parent
LOCAL_MP3_JS=os.environ.get("JWVD_LOCAL_MP3_JS","")
LOCAL_MP3_SHA256="15d285e2587b3bdbfd18a68de6ce07cc074f7480a82c3815da2dc1c348ec6df4"
TOKEN=re.compile(r"^[A-Za-z0-9_-]{1,160}$")
MAX=8*1024*1024
CACHE={}; LOCK=threading.Lock(); LIMIT=threading.BoundedSemaphore(4)
def trusted(raw):
 try:
  u=urlparse(raw or ""); h=u.hostname or ""
  return raw if u.scheme=="https" and not u.username and not u.password and u.port in (None,443) and (h=="jw.org" or h.endswith(".jw.org") or h=="jw-cdn.org" or h.endswith(".jw-cdn.org")) else None
 except ValueError: return None
class NoRedirect(HTTPRedirectHandler):
 def redirect_request(self,*args,**kwargs): return None
OPENER=build_opener(NoRedirect())
def get(path,params):
 url=BASE+path+"?"+urlencode(params)
 with LOCK:
  hit=CACHE.get(url)
  if hit and time.monotonic()-hit[0]<300:return hit[1]
 if not LIMIT.acquire(timeout=2):raise RuntimeError("Serveur occupé")
 try:
  with OPENER.open(Request(url,headers={"Accept":"application/json","User-Agent":"JWVD-PWA-DEV/1.0"}),timeout=15) as f:
   data=f.read(MAX+1)
   if len(data)>MAX:raise ValueError("Réponse trop volumineuse")
   obj=json.loads(data)
  with LOCK:
   while CACHE and (len(CACHE)>=16 or sum(v[2] for v in CACHE.values())+len(data)>12*1024*1024):CACHE.pop(next(iter(CACHE)))
   CACHE[url]=(time.monotonic(),obj,len(data))
  return obj
 finally: LIMIT.release()
def item(m):
 files=[]
 for f in m.get("files") or []:
  url=trusted(f.get("progressiveDownloadURL"))
  label=str(f.get("label") or "")
  if f.get("mimetype")!="video/mp4" or not url:continue
  files.append({"url":url,"label":label,"size":f.get("filesize"),"subtitled":bool(f.get("subtitled")),"subtitle":trusted((f.get("subtitles") or {}).get("url"))})
 if not files:return None
 return {"id":m.get("guid") or m.get("languageAgnosticNaturalKey") or m.get("title"),"title":m.get("title") or "Vidéo","date":m.get("firstPublished"),"files":files}
def items(raw):return [v for m in raw if (v:=item(m))]
def api(path,q):
 one=lambda k,default="":q.get(k,[default])[0]
 if path=="/api/health":return {"status":"ok","version":"4.20.0-pwa-dev.21-mp3","whisper":"local"}
 if path=="/api/pwa-check/proofs":return device_report.proofs(ROOT)
 if path in ("/api/pwa-check/latest","/api/pwa-check/verified"):
  return device_report.read(ROOT,verified=path.endswith("/verified"))
 if path=="/api/whisper/status":return whisper_jobs.status(one("job"))
 if path=="/api/languages":
  raw=get("/languages/F/web",{"clientType":"www"})
  return {"languages":[{"code":x.get("code"),"name":x.get("name")} for x in raw.get("languages",[]) if TOKEN.fullmatch(str(x.get("code","")))]}
 lang=one("lang","F"); key=one("key","VideoOnDemand")
 if not TOKEN.fullmatch(lang) or not TOKEN.fullmatch(key):raise ValueError("Identifiant invalide")
 if path=="/api/category":
  page=int(one("page","0"))
  if not 0<=page<=99:raise ValueError("Page invalide")
  raw=get(f"/categories/{lang}/{key}",{"detailed":1,"clientType":"www","limit":100,"offset":page*100})
  c=raw.get("category") or {}
  cats=[{"key":x.get("key"),"name":x.get("name")} for x in c.get("subcategories") or [] if TOKEN.fullmatch(str(x.get("key",""))) and "WebFeatured" not in (x.get("tags") or [])]
  total=(raw.get("pagination") or {}).get("totalCount")
  return {"name":c.get("name") or key,"categories":cats,"media":items(c.get("media") or []),"next":isinstance(total,int) and (page+1)*100<total}
 if path=="/api/media":
  return {"media":items(get(f"/media-items/{lang}/{key}",{"clientType":"www"}).get("media") or [])}
 raise KeyError("Route inconnue")
STATIC={"/qa-preview.m4a":"qa-preview.m4a","/":"index.html","/index.html":"index.html","/app.js":"app.js","/offline.js":"offline.js","/mp3-local-worker.js":"mp3-local-worker.js","/style.css":"style.css","/manifest.webmanifest":"manifest.webmanifest","/sw.js":"sw.js","/icon-192.png":"icon-192.png","/icon-512.png":"icon-512.png"}
class Handler(BaseHTTPRequestHandler):
 def send(self,status,data,mime,cache="no-store"):
  self.send_response(status);self.send_header("Content-Type",mime);self.send_header("Content-Length",str(len(data)))
  self.send_header("Cache-Control",cache);self.send_header("X-Content-Type-Options","nosniff");self.send_header("Referrer-Policy","no-referrer")
  self.send_header("Content-Security-Policy","default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; media-src blob:; manifest-src 'self'; worker-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
  self.end_headers();self.wfile.write(data)
 def do_GET(self):
  p=urlparse(self.path)
  try:
   if p.path=="/vendor/lame.min.js":
    if not LOCAL_MP3_JS:self.send(404,b"Optional DEV encoder not configured","text/plain");return
    f=Path(LOCAL_MP3_JS)
    if not f.is_file() or f.stat().st_size!=156043:self.send(404,b"Optional DEV encoder unavailable","text/plain");return
    data=f.read_bytes()
    if hashlib.sha256(data).hexdigest()!=LOCAL_MP3_SHA256:self.send(404,b"Optional DEV encoder checksum mismatch","text/plain");return
    self.send(200,data,"application/javascript");return
   if p.path in STATIC:
    f=ROOT/STATIC[p.path]; mime=mimetypes.guess_type(f.name)[0] or "application/octet-stream"
    self.send(200,f.read_bytes(),mime,"no-cache");return
   if p.path.startswith("/api/"):
    obj=api(p.path,parse_qs(p.query,keep_blank_values=True));self.send(200,json.dumps(obj,ensure_ascii=False).encode(),"application/json; charset=utf-8");return
   self.send(404,b"Not found","text/plain")
  except (ValueError,KeyError):self.send(400,b'{"error":"Parametres invalides"}',"application/json")
  except Exception:self.send(502,b'{"error":"Catalogue momentanement indisponible"}',"application/json")
 def do_POST(self):
  p=urlparse(self.path)
  if p.path=="/api/pwa-check":
   if self.headers.get("Origin")!=ORIGIN or self.headers.get("X-JWVD-Client")!="pwa" or self.headers.get("Content-Type")!="application/json":
    self.send(403,b'{"error":"Requete non autorisee"}',"application/json");return
   try:
    size=int(self.headers.get("Content-Length","0"))
    if not 0<size<=2048:raise ValueError()
    self.connection.settimeout(10);j=json.loads(self.rfile.read(size))
    report=device_report.build_report(j)
    with LOCK:device_report.store(ROOT,report)
    self.send(200,json.dumps(report).encode(),"application/json");return
   except Exception:self.send(400,b'{"error":"Controle invalide"}',"application/json");return
  if p.path=="/api/mp3":
   if self.headers.get("Origin") not in (ORIGIN,LOCAL_ORIGIN) or self.headers.get("X-JWVD-Client")!="pwa" or self.headers.get("Content-Type")!="application/octet-stream":
    self.send(403,b'{"error":"Requete non autorisee"}',"application/json");return
   if self.headers.get("Transfer-Encoding"):
    self.send(400,b'{"error":"Taille fixe requise"}',"application/json");return
   try:
    size=int(self.headers.get("Content-Length","0"));bitrate=int(parse_qs(p.query).get("bitrate",["128"])[0])
    self.connection.settimeout(30)
    data=mp3_export.convert(self.rfile,size,bitrate)
    self.send(200,data,"audio/mpeg");return
   except ValueError:self.send(400,b'{"error":"Fichier, piste audio, duree ou qualite invalide (25 Mio / 10 min max.)"}',"application/json");return
   except RuntimeError:self.send(503,b'{"error":"Encodeur indisponible ou conversion deja en cours"}',"application/json");return
   except Exception:self.send(500,b'{"error":"Conversion impossible"}',"application/json");return
  if p.path not in ("/api/whisper","/api/whisper/forget","/api/whisper/cancel"):self.send(404,b"Not found","text/plain");return
  if self.headers.get("Origin") not in (ORIGIN,LOCAL_ORIGIN) or self.headers.get("X-JWVD-Client")!="pwa" or self.headers.get("Content-Type")!="application/octet-stream":
   self.send(403,b'{"error":"Requete non autorisee"}',"application/json");return
  if p.path=="/api/whisper/cancel":
   key=parse_qs(p.query).get("job",[""])[0]
   if not re.fullmatch(r"[a-f0-9]{32}",key):self.send(400,b'{"error":"Identifiant invalide"}',"application/json");return
   if not whisper_jobs.cancel(key):self.send(409,b'{"error":"Traitement deja termine ou absent"}',"application/json");return
   self.send(202,b'{"state":"cancelling"}',"application/json");return
  if p.path=="/api/whisper/forget":
   key=parse_qs(p.query).get("job",[""])[0]
   if not re.fullmatch(r"[a-f0-9]{32}",key):self.send(400,b'{"error":"Identifiant invalide"}',"application/json");return
   if not whisper_jobs.forget(key):self.send(409,b'{"error":"Traitement en cours"}',"application/json");return
   self.send(200,b'{"state":"deleted"}',"application/json");return
  try:
   size=int(self.headers.get("Content-Length","0"));lang=parse_qs(p.query).get("lang",["auto"])[0]
   self.connection.settimeout(30)
   mode=parse_qs(p.query).get("mode",["fast"])[0]
   key=whisper_jobs.submit(self.rfile,size,lang,mode)
   self.send(202,json.dumps({"job":key}).encode(),"application/json")
  except ValueError:self.send(400,b'{"error":"Fichier invalide (25 Mio max.)"}',"application/json")
  except RuntimeError:self.send(429,b'{"error":"Une transcription est deja en cours"}',"application/json")
  except Exception:self.send(500,b'{"error":"Envoi impossible"}',"application/json")
 def log_message(self,fmt,*args):pass
if __name__=="__main__":ThreadingHTTPServer(("127.0.0.1",PORT),Handler).serve_forever()
