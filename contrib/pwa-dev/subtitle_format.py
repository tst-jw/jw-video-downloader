import math,html
def stamp(ms):
 h,ms=divmod(ms,3600000);m,ms=divmod(ms,60000);s,ms=divmod(ms,1000);return f'{h:02}:{m:02}:{s:02},{ms:03}'
def render(segments,duration,on_progress=lambda n:None):
 text=[];srt=[];vtt=['WEBVTT\n'];timed=[];structured=[];last_end=0;limit=round(duration*1000);uncued=0
 for seg in segments:
  if math.isfinite(seg.end):on_progress(min(99,max(0,round(seg.end/duration*100))))
  t=seg.text.strip()
  if not t:continue
  text.append(t)
  cue=' '.join(t.split())
  if not (math.isfinite(seg.start) and math.isfinite(seg.end)):
   uncued+=1;timed.append(f'[Sans minutage] {cue}');structured.append({'startMs':None,'endMs':None,'text':t});continue
  a=max(last_end,min(limit,round(seg.start*1000)));b=max(0,min(limit,round(seg.end*1000)))
  if b<=a:
   uncued+=1;timed.append(f'[Sans minutage] {cue}');structured.append({'startMs':None,'endMs':None,'text':t});continue
  last_end=b
  structured.append({"startMs":a,"endMs":b,"text":t})
  srt.append(f'{len(srt)+1}\n{stamp(a)} --> {stamp(b)}\n{cue}\n')
  safe=html.escape(cue,quote=False)
  vtt.append(f'{stamp(a).replace(",",".")} --> {stamp(b).replace(",",".")}\n{safe}\n')
  timed.append(f'[{stamp(a)[:8]}] {cue}')
 return {'noSpeech':not bool(text),'text':'\n'.join(text),'srt':'\n'.join(srt),'vtt':'\n'.join(vtt),'timedText':'\n'.join(timed),'uncuedSegments':uncued,'segments':structured}
