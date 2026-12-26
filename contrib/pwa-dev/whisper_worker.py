#!/usr/bin/env python3
import sys,json,subprocess,math,os,wave
from pathlib import Path
os.environ["HF_HUB_OFFLINE"]="1";os.environ["TRANSFORMERS_OFFLINE"]="1";os.environ["OMP_NUM_THREADS"]="2"
source,out,lang,mode=sys.argv[1:]
assert mode in ("fast","precise")
progress_file=Path(out).parent/"progress.json"
def progress(phase,pct=None):
 data={"phase":phase,"percent":pct}
 f=progress_file.with_suffix(".tmp");f.write_text(json.dumps(data));f.replace(progress_file)
progress("preparation")
def fail(code):
 (Path(out).parent/'error.json').write_text(json.dumps({'code':code}))
 raise SystemExit(2)
formats='wav,mp3,mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,ogg,flac,aac,aiff,caf'
args=['-protocol_whitelist','file,pipe','-format_whitelist',formats]
try:
 probe=json.loads(subprocess.check_output(['/usr/bin/ffprobe','-v','error',*args,'-show_entries','format=duration:stream=codec_type','-of','json',source],timeout=20,text=True))
except (subprocess.SubprocessError,ValueError,OSError):fail('invalid_media')
if not any(x.get('codec_type')=='audio' for x in probe.get('streams',[])):fail('no_audio')
try:duration=float(probe.get('format',{}).get('duration','nan'))
except (TypeError,ValueError):fail('duration_unknown')
if not math.isfinite(duration) or duration<=0:fail('duration_unknown')
if duration>600:fail('duration_limit')
wav=str(Path(out).parent/'decoded.wav')
try:
 subprocess.run(['/usr/bin/ffmpeg','-nostdin','-v','error',*args,'-i',source,'-map','0:a:0','-vn','-t','600','-ac','1','-ar','16000','-y',wav],check=True,timeout=60)
 with wave.open(wav,"rb") as decoded:duration=decoded.getnframes()/decoded.getframerate()
except (subprocess.SubprocessError,OSError,EOFError,wave.Error):fail('decode_failed')
if not 0<duration<=600:fail('decode_failed')
root=Path.home()/'.cache/huggingface/hub/models--Systran--faster-whisper-small/snapshots'
model=next((p for p in root.glob('*') if all((p/x).is_file() for x in ('model.bin','config.json','tokenizer.json'))),None)
if model is None:fail('model_unavailable')
from faster_whisper import WhisperModel
progress("model")
w=WhisperModel(str(model),device='cpu',compute_type='int8',cpu_threads=2,num_workers=1,local_files_only=True)
progress("transcription",0)
segments,info=w.transcribe(wav,language=None if lang=='auto' else lang,beam_size=5 if mode=="precise" else 1,vad_filter=True)
from subtitle_format import render
d=render(segments,duration,lambda n:progress("transcription",n))
d.update(language=info.language,duration=duration,mode=mode)
prob=getattr(info,"language_probability",None)
d["languageAuto"]=lang=="auto"
d["languageProbability"]=round(prob,3) if lang=="auto" and isinstance(prob,(int,float)) and math.isfinite(prob) and 0<=prob<=1 else None
progress("finalisation",99)
Path(out).write_text(json.dumps(d,ensure_ascii=False),encoding='utf-8')
