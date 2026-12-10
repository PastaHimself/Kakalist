"""Run the existing Kotlin desktop import client against the already packaged native binary, on the host OS."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

def main(archive, gradle):
    root=Path(__file__).resolve().parents[3]
    lib=gradle/'lib'
    std,=lib.glob('kotlin-stdlib-[0-9]*.jar')
    sources=[root/'shared/src/commonMain/kotlin/com/metrolist/shared/playlistimport/M3uRecords.kt',
             root/'desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/playlistimport/RustPlaylistClient.kt',
             root/'rust/player/tests/jvm/BridgeSmoke.kt']
    with tempfile.TemporaryDirectory(prefix='kakalist-actual-kotlin-') as t:
        d=Path(t); name='kakalist.exe' if os.name=='nt' else 'kakalist'
        with zipfile.ZipFile(archive) as z:
            exe=Path(z.extract(name,d));exe.chmod(z.getinfo(name).external_attr>>16&0o777)
        jar=d/'gate.jar';compilerpath=os.pathsep.join(str(lib/s) for s in ['*','plugins/*'])
        subprocess.run(['java','-Xmx512m','-cp',compilerpath,'org.jetbrains.kotlin.cli.jvm.K2JVMCompiler','-no-stdlib','-no-reflect','-classpath',str(std),'-d',str(jar),*map(str,sources)],check=True,timeout=150)
        subprocess.run(['java','-cp',os.pathsep.join([str(jar),str(std)]),'com.metrolist.desktop.playlistimport.BridgeSmokeKt',str(exe)],check=True,timeout=90)
if __name__=='__main__':
    archive,=Path(sys.argv[1]).glob('kakalist-offline-*.zip')
    if len(sys.argv)>2:gradle=Path(sys.argv[2])
    else:
        gradle_home=Path(os.environ.get('GRADLE_USER_HOME',str(Path.home()/'.gradle')))
        v=(Path(__file__).resolve().parents[3]/'gradle/wrapper/gradle-wrapper.properties').read_text().split('distributions/gradle-',1)[1].split('-bin.zip',1)[0]
        gradle,=(gradle_home/'wrapper'/'dists'/('gradle-'+v+'-bin')).glob('*/gradle-'+v)
    main(archive,gradle)
