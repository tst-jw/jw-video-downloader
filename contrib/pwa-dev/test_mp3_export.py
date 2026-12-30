import io, json, os, shutil, subprocess, tempfile, threading, unittest
from pathlib import Path
from urllib.request import Request, urlopen
from urllib.error import HTTPError
from http.server import ThreadingHTTPServer
import mp3_export, server

@unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "FFmpeg/ffprobe requis")
class MP3Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp=tempfile.TemporaryDirectory()
        q=Path(cls.tmp.name)
        cls.video=q/"input.mp4"; cls.silent=q/"silent.mp4"
        for file,args in [(cls.video,["-f","lavfi","-i","sine=frequency=440:sample_rate=44100"]),
                          (cls.silent,[])]:
            subprocess.run(["ffmpeg","-v","error","-f","lavfi","-i","color=c=black:s=64x64:r=5",*args,
                            "-t","2","-c:v","libx264","-pix_fmt","yuv420p","-y",str(file)],check=True)
        cls.http=ThreadingHTTPServer(("127.0.0.1",0),server.Handler)
        cls.thread=threading.Thread(target=cls.http.serve_forever,daemon=True);cls.thread.start()
        cls.base=f"http://127.0.0.1:{cls.http.server_port}"
    @classmethod
    def tearDownClass(cls):
        cls.http.shutdown();cls.http.server_close();cls.thread.join();cls.tmp.cleanup()
    def request(self,data,bitrate=128,origin=None,client="pwa"):
        return urlopen(Request(self.base+"/api/mp3?bitrate="+str(bitrate),data=data,
            headers={"Origin":origin or server.ORIGIN,"Content-Type":"application/octet-stream","X-JWVD-Client":client}),timeout=35)
    def test_three_bitrates_actual_http_and_decode(self):
        for rate in (96,128,192):
            with self.subTest(rate=rate):
                with self.request(self.video.read_bytes(),rate) as r:
                    self.assertEqual(r.headers.get_content_type(),"audio/mpeg");data=r.read()
                result=Path(self.tmp.name)/f"{rate}.mp3";result.write_bytes(data)
                info=json.loads(subprocess.check_output(["ffprobe","-v","error","-show_entries",
                    "stream=codec_name,codec_type:format=duration","-of","json",str(result)]))
                self.assertEqual([(i["codec_name"],i["codec_type"]) for i in info["streams"]],[("mp3","audio")])
                self.assertAlmostEqual(float(info["format"]["duration"]),2,delta=.1)
                subprocess.run(["ffmpeg","-nostdin","-v","error","-i",str(result),"-f","null","-"],check=True)
    def test_invalid_file(self):
        with self.assertRaises(HTTPError) as e:self.request(b"not media")
        self.assertEqual(e.exception.code,400)
    def test_no_audio(self):
        with self.assertRaises(HTTPError) as e:self.request(self.silent.read_bytes())
        self.assertEqual(e.exception.code,400)
    def test_bad_quality(self):
        with self.assertRaises(HTTPError) as e:self.request(self.video.read_bytes(),999)
        self.assertEqual(e.exception.code,400)
    def test_origin_guard(self):
        with self.assertRaises(HTTPError) as e:self.request(self.video.read_bytes(),origin="https://invalid.example")
        self.assertEqual(e.exception.code,403)
    def test_client_guard(self):
        with self.assertRaises(HTTPError) as e:self.request(self.video.read_bytes(),client="invalid")
        self.assertEqual(e.exception.code,403)
    def test_input_size_and_truncated(self):
        for size in (0,mp3_export.MAX_INPUT+1,100):
            with self.assertRaises(ValueError):mp3_export.convert(io.BytesIO(b"short"),size,128)
    def test_source_preserved(self):
        import hashlib
        before=hashlib.sha256(self.video.read_bytes()).digest()
        with self.request(self.video.read_bytes()) as r:self.assertGreater(len(r.read()),0)
        self.assertEqual(before,hashlib.sha256(self.video.read_bytes()).digest())
    def test_concurrency(self):
        self.assertTrue(mp3_export.SLOT.acquire(False))
        try:
            with self.assertRaises(RuntimeError):mp3_export.convert(io.BytesIO(b"x"),1,128)
        finally:mp3_export.SLOT.release()
    def test_duration_limit(self):
        import wave
        media=io.BytesIO()
        with wave.open(media,"wb") as w:
            w.setnchannels(1);w.setsampwidth(1);w.setframerate(8000);w.writeframes(bytes([128])*(601*8000))
        data=media.getvalue()
        with self.assertRaises(HTTPError) as e:self.request(data)
        self.assertEqual(e.exception.code,400)
    def test_ui_elements(self):
        with urlopen(self.base+"/") as response: html=response.read().decode()
        for tag in ("mp3file","mp3bitrate","mp3convert","mp3save","mp3result"):self.assertIn(f'id="{tag}"',html)

if __name__=="__main__":unittest.main()
