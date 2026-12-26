import unittest,math
from types import SimpleNamespace as S
from subtitle_format import render
def seg(a,b,t='test'):return S(start=a,end=b,text=t)
class SubtitleTests(unittest.TestCase):
 def test_empty(self):self.assertTrue(render([],10)['noSpeech'])
 def test_numbering(self):self.assertIn('\n2\n',render([seg(0,1),seg(2,3)],4)['srt'])
 def test_overlap(self):self.assertIn('00:00:02,000 --> 00:00:03,000',render([seg(0,2),seg(1,3)],4)['srt'])
 def test_bound(self):self.assertIn('00:00:00,000 --> 00:00:02,000',render([seg(-1,5)],2)['srt'])
 def test_nonfinite(self):self.assertEqual(render([seg(math.nan,1)],2)['uncuedSegments'],1)
 def test_zero(self):self.assertEqual(render([seg(1,1,'retain me')],2)['text'],'retain me')
 def test_vtt_escape(self):self.assertIn('a &lt;b&gt; &amp; c',render([seg(0,1,'a <b> & c')],2)['vtt'])
 def test_linebreak(self):self.assertIn('first second',render([seg(0,1,'first\n\nsecond')],2)['srt'])
 def test_order(self):self.assertEqual(render([seg(2,3),seg(0,1)],4)['uncuedSegments'],1)
 def test_progress(self):
  values=[];render([seg(0,1),seg(1,2)],2,values.append);self.assertEqual(values,[50,99])
 def test_structured(self):self.assertEqual(render([seg(0.125,1.25,'hi')],2)['segments'],[{'startMs':125,'endMs':1250,'text':'hi'}])
 def test_uncued_structured(self):self.assertEqual(render([seg(1,1,'retained')],2)['segments'],[{'startMs':None,'endMs':None,'text':'retained'}])
if __name__=='__main__':unittest.main()
