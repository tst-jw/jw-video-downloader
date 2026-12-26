import io,tempfile,unittest
from unittest.mock import patch
from pathlib import Path
import whisper_jobs as w
class CleanupTests(unittest.TestCase):
 def test_normal(self):
  t=tempfile.TemporaryDirectory();Path(t.name,'file').write_text('test');self.assertTrue(w.cleanup_tmp(t));self.assertFalse(Path(t.name).exists())
 def test_none(self):self.assertTrue(w.cleanup_tmp(None))
 def test_failed_cleanup_releases_slot(self):
  class Broken:
   name='/nonexistent/jwvd-test'
   def cleanup(self):raise OSError('simulated cleanup failure')
  with patch.object(w.tempfile,'TemporaryDirectory',return_value=Broken()):
   with self.assertRaises(OSError):w.submit(io.BytesIO(b'x'),1,'en')
   self.assertFalse(w.BUSY)
 def test_incomplete_upload_releases_slot(self):
  with self.assertRaises(ValueError):w.submit(io.BytesIO(b''),1,'en')
  self.assertFalse(w.BUSY)
if __name__=='__main__':unittest.main()
