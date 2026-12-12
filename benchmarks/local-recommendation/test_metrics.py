import unittest, math
import numpy as np
from evaluate import measure,query_cohorts,bootstrap,stable_query_key
from models import segment,fold,q8,dq8
class Tests(unittest.TestCase):
 def test_metric_rank(self):
    a=measure(list(range(22)),2,list(range(22)),np.ones(22),22)
    self.assertEqual(a[:5],(.5,1.,1.,1/3,1.))
    self.assertEqual(measure(list(range(22)),21,list(range(22)),np.ones(22),22)[:4],(0.,0.,0.,1/22))
    self.assertEqual(measure(list(range(22)),-1,list(range(22)),np.ones(22),22)[:4],(0.,0.,0.,0.))
 def test_cohorts(self):
    self.assertEqual(query_cohorts([],100,2,{2:10}),['all','cold','item_new','artist_new'])
    self.assertEqual(query_cohorts([(90,2)],100,2,{2:5}),['all','sparse','item_repeat','artist_repeat','in_session'])
 def test_bootstrap(self):self.assertEqual(bootstrap([0.,0.,0.]),[0.,0.,0.])
 def test_boundaries(self):self.assertEqual([len(s) for s in segment([(0,2),(1800,3),(3601,4)])],[2,1])
 def test_fold(self):
    x=fold(np.eye(2),{0:2})
    self.assertAlmostEqual(x[0],41/41.1);self.assertEqual(x[1],0.)
    self.assertEqual(tuple(fold(np.eye(2),{})),(0,0))
 def test_quant(self):
    a=np.array([[0,0],[-1,.5]],dtype='f')
    self.assertTrue(np.allclose(dq8(q8(a)),a,atol=.004))
 def test_selection(self):self.assertEqual(stable_query_key(100,50),stable_query_key(100,50))
if __name__=='__main__':unittest.main()
