"""Opt-in desktop test. Run in a logged-in macOS 15+ session with the pointer still."""
import json
from pathlib import Path
import re
import signal
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
APP = ROOT / 'target/debug/Filide-Fluctus-Cursor'
FIXTURE = ROOT / 'tests/macos/run-fixture.sh'
EXPECTED = ('Normal Text Pointer Crosshair Grab UnknownCustom ColResize RowResize '
            'EwResize NsResize NwseResize NeswResize NwseResize NeswResize EwResize NsResize Normal')


def trial(config, hide, stop=None):
    args = [APP, '--macos-prototype', '--config', config, '--seconds', '12']
    with subprocess.Popen(args, stderr=subprocess.PIPE, text=True) as app:
        try:
            start = []
            for line in app.stderr:
                start.append(line)
                if 'first frame presented' in line:
                    break
            log = ''.join(start)
            if f'hide_count_held={str(hide).lower()}' not in log:
                raise RuntimeError(log)
            geometry = re.search(
                r'geometry points=([\d.]+)x([\d.]+) raster_pixels=(\d+)x(\d+) contents_scale=([\d.]+)',
                log)
            if not geometry:
                raise RuntimeError(log)
            width_pt, height_pt, width_px, height_px, scale = map(float, geometry.groups())
            if (width_pt != 128 or height_pt != 128 or
                    width_px != width_pt * scale or height_px != height_pt * scale):
                raise RuntimeError(log)
            print(geometry.group())
            if stop:
                app.send_signal(stop)
                log += app.communicate(timeout=5)[1]
            else:
                # Drain stderr while the fixture runs, even if every frame is slow.
                with subprocess.Popen([FIXTURE, '--cycle']) as fixture:
                    log += app.communicate(timeout=15)[1]
                    if fixture.wait(timeout=3):
                        raise RuntimeError(log)
        finally:
            if app.poll() is None:
                app.terminate()
        if app.returncode or 'Balanced hide count.' not in log or (
                'external_cursor_packs=1 external_motion_packs=1' not in log):
            raise RuntimeError(log)
        if not stop:
            print(f'hide_native_cursor={hide}')
            for line in log.splitlines():
                if 'timing stage=' in line or 'slow stage=' in line or ' detail ' in line:
                    print(line)
            counts = dict(re.findall(r'timing stage=(\w+) calls=(\d+)', log))
            if not {'sample', 'render', 'present', 'pump_events'} <= counts.keys():
                raise RuntimeError(log)
            hides = int(counts.get('hide', 0))
            if hides != int(counts.get('show', 0)) or (hide and hides < 2) or (not hide and hides):
                raise RuntimeError(log)
            roles = ' '.join(re.findall(r'role=(\w+)', log))
            if EXPECTED not in roles or not re.search(r'native_yield_samples=[1-9]', log):
                raise RuntimeError(log)
        print(log.splitlines()[-1])


def main():
    subprocess.run(['cargo', 'build', '--locked', '-p', 'filide-fluctus-cursor'], cwd=ROOT, check=True)
    config = json.loads((ROOT / 'assets/default-config.json').read_text())
    config['enabled_cursor_packs'] = [str(ROOT / 'assets/packs/filide-cursor.ffcpack')]
    config['enabled_motion_packs'] = [str(ROOT / 'assets/packs/fluctus-extra.ffmpack')]
    with tempfile.TemporaryDirectory() as work:
        path = Path(work) / 'settings.json'
        for hide in (False, True):
            config['hide_native_cursor'] = hide
            path.write_text(json.dumps(config))
            trial(path, hide)
        for stop in (signal.SIGINT, signal.SIGTERM):
            trial(path, True, stop)
    print('PASS: point/pixel geometry, packs, role sequence, native yield, timeout, SIGINT and SIGTERM')


if __name__ == '__main__':
    main()
