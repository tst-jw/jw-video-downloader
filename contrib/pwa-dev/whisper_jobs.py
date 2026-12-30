import os,time,threading,uuid,tempfile,subprocess,json,signal
from pathlib import Path
LOCK=threading.Lock(); JOBS={}; CANCELLED=set(); BUSY=False; MAX=25*1024*1024
ROOT=Path(__file__).parent
def status(key):
 with LOCK:
  now=time.monotonic()
  for k,v in list(JOBS.items()):
   if v['state'] in ('done','error','cancelled') and now-v['updated']>1800:JOBS.pop(k,None)
  j=JOBS.get(key)
  if not j:return {'state':'missing'}
  result={k:v for k,v in j.items() if k not in ('updated','progressPath')}
  if j['state']=='processing':
   try:
    data=json.loads(Path(j['progressPath']).read_text())
    if data.get('phase') in ('preparation','model','transcription','finalisation'):result['progress']=data
   except (OSError,ValueError,KeyError):pass
  return result
def cancel(key):
 with LOCK:
  j=JOBS.get(key)
  if not j or j['state']!='processing':return False
  CANCELLED.add(key)
  return True
def forget(key):
 with LOCK:
  j=JOBS.get(key)
  if j and j['state']=='processing':return False
  JOBS.pop(key,None)
  return True
def expire(key):
 with LOCK:
  j=JOBS.get(key)
  if j and j['state'] in ('done','error','cancelled') and time.monotonic()-j['updated']>=1799:JOBS.pop(key,None)
def cleanup_tmp(tmp):
 if tmp is None:return True
 for _ in range(2):
  try:
   tmp.cleanup()
   # TemporaryDirectory may have detached its finalizer after an earlier failure.
   if not Path(tmp.name).exists():return True
  except OSError:pass
 return False
def submit(stream,size,lang,mode="fast"):
 global BUSY
 if mode not in ('fast','precise') or size<=0 or size>MAX or lang not in ('auto','fr','en','es','nl','de','it','pt'):raise ValueError('Invalid upload')
 with LOCK:
  if BUSY:raise RuntimeError('busy')
  for k,v in list(JOBS.items()):
   if v['state'] in ('done','error','cancelled') and time.monotonic()-v['updated']>1800:JOBS.pop(k,None)
  if len(JOBS)>=20:raise RuntimeError('busy')
  BUSY=True
 tmp=None;key=None
 try:
  tmp=tempfile.TemporaryDirectory(prefix='jwvd-whisper-')
  p=Path(tmp.name)/'upload.bin'
  with p.open('wb') as f:
   remaining=size
   while remaining:
    block=stream.read(min(65536,remaining))
    if not block:raise ValueError('Incomplete upload')
    f.write(block);remaining-=len(block)
  key=uuid.uuid4().hex
  with LOCK:JOBS[key]={'state':'processing','updated':time.monotonic(),'progressPath':str(Path(tmp.name)/'progress.json')}
  threading.Thread(target=run,args=(key,tmp,p,lang,mode),daemon=True).start()
  return key
 except Exception:
  try:clean=cleanup_tmp(tmp)
  finally:
   with LOCK:
    if key:JOBS.pop(key,None)
    BUSY=False
  if not clean:raise OSError('Temporary upload cleanup incomplete')
  raise
def run(key,tmp,p,lang,mode):
 global BUSY
 try:
  out=Path(tmp.name)/'result.json'
  env=dict(os.environ,HF_HUB_OFFLINE='1',TRANSFORMERS_OFFLINE='1',OMP_NUM_THREADS='2')
  proc=subprocess.Popen(['/usr/bin/nice','-n','10','/usr/bin/python3',str(ROOT/'whisper_worker.py'),str(p),str(out),lang,mode],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
  deadline=time.monotonic()+600
  try:
   while proc.poll() is None:
    with LOCK:stop=key in CANCELLED
    if stop or time.monotonic()>=deadline:raise RuntimeError('Stopped')
    try:proc.wait(timeout=0.25)
    except subprocess.TimeoutExpired:pass
   if proc.returncode:raise RuntimeError('Worker failed')
  finally:
   if proc.poll() is None:
    try:os.killpg(proc.pid,signal.SIGTERM)
    except ProcessLookupError:pass
    try:proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
     try:os.killpg(proc.pid,signal.SIGKILL)
     except ProcessLookupError:pass
     proc.wait()
  if out.stat().st_size>512*1024:raise ValueError('Output too large')
  d=json.loads(out.read_text()); result={'state':'done','result':d}
 except Exception:
  messages={'invalid_media':'Fichier illisible ou format non pris en charge.','no_audio':'Ce fichier ne contient aucune piste audio.','duration_unknown':'Durée du fichier non détectée.','duration_limit':'Fichier trop long : durée maximale de 10 minutes.','decode_failed':'La piste audio est illisible.','model_unavailable':'Modèle Whisper local indisponible.'}
  try:code=json.loads((Path(tmp.name)/'error.json').read_text()).get('code')
  except (OSError,ValueError,TypeError):code=None
  result={'state':'error','error':messages.get(code,'Transcription impossible. Réessaie avec un fichier audio lisible.'),'code':code if code in messages else 'processing_failed'}
 finally:
  clean=cleanup_tmp(tmp)
  with LOCK:
   if not clean:result={'state':'error','code':'cleanup_failed','error':'Nettoyage temporaire incomplet. Réessaie ultérieurement.'}
   elif key in CANCELLED:result={'state':'cancelled'}
   CANCELLED.discard(key)
   JOBS[key]=dict(result,updated=time.monotonic());BUSY=False
  timer=threading.Timer(1800,expire,args=(key,));timer.daemon=True;timer.start()
