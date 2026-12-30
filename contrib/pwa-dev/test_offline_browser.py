"""Optional real Chromium test on local server; no external catalogue activity."""
import os,subprocess,tempfile,threading,unittest,shutil
from pathlib import Path
from http.server import ThreadingHTTPServer
import server

@unittest.skipUnless(shutil.which("node") and shutil.which("ffmpeg") and shutil.which("ffprobe"),"Node, FFmpeg and ffprobe requis")
class BrowserTest(unittest.TestCase):
    def test_offline_local_library_and_catalog(self):
        chrome=os.environ.get("CHROME_BIN","/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        if not Path(chrome).exists():self.skipTest("Chrome indisponible")
        old_api=server.api;old_origin=server.ORIGIN
        def fake_api(path,q):
            if path=="/api/languages":return {"languages":[{"code":"F","name":"Français"}]}
            if path=="/api/category":return {"name":"Fixture","categories":[],"media":[{"id":"fixture","title":"Média synthétique","files":[{"url":"https://jw.org/fixture-never-fetched.mp4","label":"360p","size":100}]}],"next":False}
            if path=="/api/pwa-check/proofs":return {}
            return old_api(path,q)
        http=ThreadingHTTPServer(("127.0.0.1",0),server.Handler)
        t=threading.Thread(target=http.serve_forever,daemon=True)
        url=f"http://127.0.0.1:{http.server_port}"
        server.api=fake_api;server.ORIGIN=url;t.start()
        try:
            with tempfile.TemporaryDirectory() as d:
                root=Path(d);fixture=root/"test.mp4";out=root/"downloads";out.mkdir()
                subprocess.run(["ffmpeg","-v","error","-f","lavfi","-i","color=c=black:s=64x64:r=5","-f","lavfi","-i","sine=frequency=440","-t","2","-c:v","libx264","-pix_fmt","yuv420p","-y",str(fixture)],check=True)
                mp3=root/"test.mp3";srt=root/"test.srt"
                subprocess.run(["ffmpeg","-v","error","-i",str(fixture),"-vn","-c:a","libmp3lame","-y",str(mp3)],check=True)
                srt.write_text("1\n00:00:00,000 --> 00:00:02,000\nSous-titre synthétique\n",encoding="utf-8")
                subprocess.run(["node",str(Path(__file__).with_name("test_offline_browser.mjs")),url,str(fixture),str(out),str(mp3),str(srt)],check=True,timeout=100)
                self.assertEqual((out/"test.mp3").read_bytes(),mp3.read_bytes())
                self.assertTrue(srt.exists())
        finally:
            http.shutdown();http.server_close();t.join();server.api=old_api;server.ORIGIN=old_origin
if __name__=="__main__":unittest.main()
