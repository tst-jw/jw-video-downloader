"""Bounded local-file MP3 conversion. No remote URLs or persistent media."""
import json, math, os, shutil, subprocess, tempfile, threading
from pathlib import Path

MAX_INPUT=25*1024*1024
MAX_DURATION=600
MAX_OUTPUT=16*1024*1024
BITRATES={96,128,192}
FORMATS="wav,mp3,mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,ogg,flac,aac,aiff,caf"
SLOT=threading.BoundedSemaphore(1)

def binary(name):
    value=os.environ.get("JWVD_"+name.upper()) or shutil.which(name)
    if not value: raise RuntimeError("Encodeur indisponible")
    return value

def execute(args,timeout):
    try:
        return subprocess.run(args,check=True,timeout=timeout,stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE,stderr=subprocess.PIPE).stdout
    except (subprocess.SubprocessError,OSError) as exc:
        raise ValueError("Média illisible ou conversion impossible") from exc

def convert(stream,size,bitrate):
    if not isinstance(size,int) or not 0<size<=MAX_INPUT or bitrate not in BITRATES:
        raise ValueError("Fichier ou qualité invalide")
    if not SLOT.acquire(blocking=False): raise RuntimeError("Conversion déjà en cours")
    try:
        with tempfile.TemporaryDirectory(prefix="jwvd-mp3-") as directory:
            src=Path(directory)/"source"; dst=Path(directory)/"audio.mp3"
            with src.open("wb") as out:
                left=size
                while left:
                    chunk=stream.read(min(left,65536))
                    if not chunk: raise ValueError("Fichier incomplet")
                    out.write(chunk);left-=len(chunk)
            common=["-v","error","-protocol_whitelist","file,pipe","-format_whitelist",FORMATS]
            probe=json.loads(execute([binary("ffprobe"),*common,"-select_streams","a:0",
                "-show_entries","stream=codec_type,channels,duration:format=duration",
                "-of","json",str(src)],20))
            streams=probe.get("streams",[])
            try:
                duration=float(probe.get("format",{}).get("duration") or streams[0].get("duration"))
            except (TypeError,ValueError,IndexError): raise ValueError("Durée non vérifiable")
            if not streams or not math.isfinite(duration) or not 0<duration<=MAX_DURATION:
                raise ValueError("Piste audio absente ou limite de 10 minutes")
            channels=streams[0].get("channels")
            if not isinstance(channels,int) or not 1<=channels<=16: raise ValueError("Canaux invalides")
            execute([binary("ffmpeg"),"-nostdin",*common,"-threads","1","-i",str(src),
                "-map","0:a:0","-vn","-sn","-dn","-map_metadata","-1","-map_chapters","-1",
                "-t",str(MAX_DURATION),"-ac",str(min(channels,2)),"-ar","44100",
                "-c:a","libmp3lame","-b:a",f"{bitrate}k","-fs",str(MAX_OUTPUT),"-y",str(dst)],90)
            if not dst.exists() or not 0<dst.stat().st_size<MAX_OUTPUT: raise ValueError("MP3 invalide")
            return dst.read_bytes()
    finally: SLOT.release()
