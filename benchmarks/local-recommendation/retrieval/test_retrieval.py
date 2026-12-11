import unittest
from retrieval import prepare,mk,bootstrap,interleave
class Tests(unittest.TestCase):
 def setUp(self):
  self.arts={k:k for k in range(1800)}
  self.train=[(k*60,k%13,k) for k in range(1300)]
  self.model=prepare(self.train,self.arts)
 def test_cold_identical(self):
  a,b,c=(mk(x,100000,[],self.arts,self.model) for x in 'ABC')
  self.assertEqual(list(a),list(b));self.assertEqual(list(a),list(c));self.assertEqual(len(a),256)
 def test_outside_train_requires_prior_own_event(self):
  for mode in 'ABC':self.assertNotIn(1700,mk(mode,100000,[],self.arts,self.model))
  for mode in 'BC':self.assertIn(1700,mk(mode,100000,[(99900,1700)],self.arts,self.model))
  self.assertNotIn(1700,mk('A',100000,[(99900,1700)],self.arts,self.model))
 def test_session_source_not_bridged_over_gap(self):
  h=[(100,1601),(200,1602),(400,1601)]
  self.assertEqual(mk('B',401,h,self.arts,self.model)[1602],'own session successor')
  self.assertEqual(mk('B',2550,h,self.arts,self.model)[1602],'recent local')
 def test_index_caps(self):
  *_,by_a,n=self.model
  self.assertTrue(all(len(v)<=8 for d in (by_a,n) for v in d.values()))
  self.assertEqual(list(interleave([[1,2],[],[3]])),[1,3,2])
 def test_paired_constant(self):self.assertEqual(bootstrap([0,0]),[0.,0.,0.])
if __name__=='__main__':unittest.main()
