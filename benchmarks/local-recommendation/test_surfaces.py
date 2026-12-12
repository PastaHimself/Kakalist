import unittest,collections,numpy as np
from surfaces import context,eligibility,pool_for
class Pool:
 def __init__(self):
  self.cat=list(range(10000,11024));self.idx={i:k for k,i in enumerate(self.cat)}
  self.size=len(self.cat);self.ids=range(self.size);self.a=[i%311 for i in self.cat];self.pop=np.arange(1024,0,-1)
class Tests(unittest.TestCase):
 def setUp(self):
  self.m=Pool();self.arts={i:i%311 for i in self.m.cat};self.arts[50000]=41
 def test_pool_only_from_training(self):
  h=[(1,50000),(2,10533)]
  p=pool_for(self.m,h,self.arts)
  self.assertEqual(len(p),256);self.assertEqual(len(set(p)),256)
  self.assertIn(self.m.idx[10533],p);self.assertTrue(all(0<=i<1024 for i in p));self.assertNotIn(50000,p)
 def test_256plus96_wire_bijective(self):
  m=self.m;h=[(k,10999-k) for k in range(96)];p=list(range(256))
  body,obs=context(m,h,self.arts,p,100);self.assertEqual(len(body),352*5)
  flat=[body[k] for k in range(0,len(body),5)]
  self.assertEqual(len(set(flat)),352);self.assertEqual(min(flat),1);self.assertEqual(max(flat),352)
 def test_eligibility_intersection(self):
  m=self.m;p=[i for i in range(256)];obs=[(n,10000+i) for n,i in enumerate([8,3,7,3,9])]
  self.assertEqual(set(p)-eligibility(m,p,obs,'discovery'),{8,3,7,9})
  self.assertEqual(set(p)-eligibility(m,p,obs,'autoplay'),{3,7,9})
  self.assertEqual(set(p)-eligibility(m,p,obs,'home'),set())
 def test_outside_history_window(self):
  m=self.m;h=[(0,10000)]+[(i+1,10001) for i in range(96)]
  b,obs=context(m,h,self.arts,[0,1,2],200)
  self.assertIn(0,eligibility(m,[0,1,2],obs,'discovery'));self.assertNotIn(1,eligibility(m,[0,1,2],obs,'discovery'))
 def test_reject_future(self):
  with self.assertRaises(AssertionError):context(self.m,[(100,10000)],self.arts,[0],99)
if __name__=='__main__':unittest.main()
