"""Optional real Chromium test; encoder is a local verified DEV asset, never fetched by test."""
import os,subprocess,tempfile,threading,unittest,shutil,time
from pathlib import Path
from http.server import ThreadingHTTPServer
import server

@unittest.skipUnless(server.LOCAL_MP3_JS and shutil.which("node") and shutil.which("ffmpeg") and shutil.which("ffprobe"),"Optional verified local encoder, Node, FFmpeg and ffprobe requis")
class OfflineMP3Test(unittest.TestCase):
    def test_mp3_offline_three_rates_server_stopped(self):
        chrome=os.environ.get("CHROME_BIN","/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        if not Path(chrome).exists():self.skipTest("Chrome indisponible")
        old_api=server.api;old_origin=server.ORIGIN
        def fake_api(path,q):
            if path=="/api/languages":return {"languages":[{"code":"F","name":"Français"}]}
            if path=="/api/category":return {"name":"Fixture","categories":[],"media":[],"next":False}
            if path=="/api/pwa-check/proofs":return {}
            return old_api(path,q)
        http=ThreadingHTTPServer(("127.0.0.1",0),server.Handler)
        t=threading.Thread(target=http.serve_forever,daemon=True)
        url=f"http://127.0.0.1:{http.server_port}"
        server.api=fake_api;server.ORIGIN=url;t.start()
        stopped=threading.Event()
        try:
            with tempfile.TemporaryDirectory() as d:
                root=Path(d);fixture=root/"test.mp4";out=root/"downloads";out.mkdir();marker=root/"stop"
                def stop_server():
                    while not marker.exists() and not stopped.is_set():time.sleep(.1)
                    if stopped.is_set():return
                    http.shutdown();http.server_close();str_marker=Path(str(marker)+".stopped");str_marker.write_text("stopped");stopped.set()
                thread=threading.Thread(target=stop_server,daemon=True);thread.start()
                subprocess.run(["ffmpeg","-v","error","-f","lavfi","-i","color=c=black:s=64x64:r=5","-f","lavfi","-i","sine=frequency=440","-t","2","-c:v","libx264","-pix_fmt","yuv420p","-y",str(fixture)],check=True)
                subprocess.run(["node",str(Path(__file__).with_name("test_offline_mp3_browser.mjs")),url,str(fixture),str(out),str(marker)],check=True,timeout=140)
                self.assertTrue(stopped.is_set())
                for rate in (96,128,192):
                    file=out/f"rate-{rate}.mp3";self.assertTrue(file.is_file())
                    subprocess.run(["ffmpeg","-v","error","-i",str(file),"-f","null","-"],check=True)
                    bitrate=int(subprocess.check_output(["ffprobe","-v","error","-select_streams","a:0","-show_entries","stream=bit_rate","-of","csv=p=0",str(file)]))
                    self.assertLess(abs(bitrate-rate*1000),3000)
        finally:
            stopped.set();http.shutdown();http.server_close();t.join();server.api=old_api;server.ORIGIN=old_origin
if __name__=="__main__":unittest.main()
