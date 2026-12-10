"""Read-only, offline, fail-closed check of an APK's FINAL merged manifest. No adb or device access."""
import argparse, subprocess, xml.etree.ElementTree as ET
NS='{http://schemas.android.com/apk/res/android}'
PKG='com.metrolist.music.benchmark'
def verify(xml):
    m=ET.fromstring(xml); app=m.find('application')
    def require(ok,message):
        if not ok: raise ValueError(message)
    require(m.get('package')==PKG and not m.get(NS+'sharedUserId'),'unexpected or shared package ID')
    require(app is not None and app.get(NS+'debuggable','false')=='false' and app.get(NS+'allowBackup')=='false','debuggable or backup enabled')
    require(any(x.get(NS+'shell')=='true' for x in app.findall('profileable')),'not shell profileable')
    require(not any(x.tag.startswith('uses-permission') and x.get(NS+'name')=='android.permission.INTERNET' for x in m),'internet permission present')
    require(any(x.get(NS+'name')=='com.metrolist.android.perf.HomeFixtureActivity' and x.get(NS+'exported')=='true' for x in app.findall('activity')),'fixture not installed')
    for p in app.findall('provider'):
        require(all(a.startswith(PKG+'.') for a in p.get(NS+'authorities','').split(';')),'foreign provider authority')
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('apk');p.add_argument('--apkanalyzer',default='apkanalyzer')
    a=p.parse_args();verify(subprocess.check_output([a.apkanalyzer,'manifest','print',a.apk],text=True))
    print('Verified offline side-by-side benchmark identity, permissions and providers.')
