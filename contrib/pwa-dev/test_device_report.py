import tempfile,unittest
from device_report import KEYS,build_report,store,read,proofs,preserve
class ProofTests(unittest.TestCase):
 def test_pending(self):
  with tempfile.TemporaryDirectory() as d:
   store(d,build_report({k:True for k in KEYS}));self.assertEqual(read(d,True)['state'],'not_tested')
 def test_preserve(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['audioPreview']=True;r=build_report(p);store(d,r)
   p['standalone']=False;store(d,build_report(p))
   self.assertEqual(read(d,True),r);self.assertEqual(read(d)['passed'],7)
 def test_invalid(self):
  with self.assertRaises(ValueError):build_report({k:1 for k in KEYS})
 def test_eight_with_audio(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['audioPreview']=True;store(d,build_report(p));self.assertEqual(read(d,True)['protocol'],2)
 def test_separate_proofs(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['standalone']=False;p['audioPreview']=True;a=build_report(p);store(d,a)
   p['standalone']=True;p['audioPreview']=False;b=build_report(p);store(d,b)
   self.assertEqual(proofs(d),{'audio':a,'standalone':b,'exports':{'state':'not_tested'}})
   self.assertEqual(read(d,True)['state'],'not_tested')
 def test_audio_not_real(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['confirmedReal']=False;p['audioPreview']=True;store(d,build_report(p));self.assertEqual(proofs(d)['audio']['state'],'not_tested')
 def test_legacy_preserve(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['standalone']=False;p['audioPreview']=True;r=build_report(p);r.pop('protocol');preserve(d,r);self.assertEqual(proofs(d)['audio'],r)
 def test_exports(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['exportsConfirmed']=True;r=build_report(p);store(d,r);self.assertEqual(proofs(d)['exports'],r)
   p['exportsConfirmed']=False;store(d,build_report(p));self.assertEqual(proofs(d)['exports'],r)
 def test_exports_not_real(self):
  with tempfile.TemporaryDirectory() as d:
   p={k:True for k in KEYS};p['iphone']=False;p['exportsConfirmed']=True;store(d,build_report(p));self.assertEqual(proofs(d)['exports']['state'],'not_tested')
 def test_diagnostics(self):
  p={k:True for k in KEYS};p.update(modeStandaloneMedia=True,modeStandaloneLegacy=False,modeLegacyPresent=True);self.assertTrue(build_report(p)['modeDiagnostics']['modeStandaloneMedia'])
 def test_inconsistent_diagnostics(self):
  p={k:True for k in KEYS};p.update(modeStandaloneMedia=False,modeStandaloneLegacy=False,modeLegacyPresent=True)
  with self.assertRaises(ValueError):build_report(p)
if __name__=='__main__':unittest.main()
