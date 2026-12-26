import unittest
from pwa_config import settings
class ConfigTests(unittest.TestCase):
 def test_default(self):self.assertEqual(settings({}),(18420,'http://127.0.0.1:18420','http://127.0.0.1:18420'))
 def test_private(self):self.assertEqual(settings({'JWVD_PWA_PORT':'18421','JWVD_PWA_ORIGIN':'https://example.test:8462'})[1],'https://example.test:8462')
 def test_http_external(self):
  with self.assertRaises(ValueError):settings({'JWVD_PWA_ORIGIN':'http://example.test'})
 def test_path(self):
  with self.assertRaises(ValueError):settings({'JWVD_PWA_ORIGIN':'https://example.test/path'})
 def test_bad_port(self):
  with self.assertRaises(ValueError):settings({'JWVD_PWA_PORT':'0'})
if __name__=='__main__':unittest.main()
