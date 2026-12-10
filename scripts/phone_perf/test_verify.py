import unittest
from verify import verify
base='<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="com.metrolist.music.benchmark"><application android:allowBackup="false"><profileable android:shell="true"/><activity android:name="com.metrolist.android.perf.HomeFixtureActivity" android:exported="true"/><provider android:authorities="com.metrolist.music.benchmark.art"/></application></manifest>'
class Manifest(unittest.TestCase):
    def test_isolated(self):verify(base)
    def test_refusals(self):
        for bad in (base.replace('.benchmark"','.debug"',1),base.replace('<application','<uses-permission android:name="android.permission.INTERNET"/><application'),base.replace('<application','<application android:debuggable="true"'),base.replace('benchmark.art','release.art'),base.replace('android:shell="true"','android:shell="false"'),base.replace('android:allowBackup="false"','android:allowBackup="true"')):
            with self.subTest(bad=bad), self.assertRaises(ValueError): verify(bad)
