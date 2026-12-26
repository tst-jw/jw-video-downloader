import json,time
from pathlib import Path
KEYS={'secure','iphone','standalone','storage','serviceWorker','manifest','catalogue','confirmedReal'}
def build_report(payload):
 if not KEYS<=set(payload)<=KEYS|{'audioPreview','exportsConfirmed','modeStandaloneMedia','modeStandaloneLegacy','modeLegacyPresent'} or any(type(v) is not bool for v in payload.values()):raise ValueError('Invalid report')
 checks={k:payload[k] for k in sorted(KEYS)}
 mode_keys={'modeStandaloneMedia','modeStandaloneLegacy','modeLegacyPresent'}
 diagnostics={k:payload[k] for k in sorted(mode_keys) if k in payload}
 if diagnostics and (set(diagnostics)!=mode_keys or checks['standalone']!=(diagnostics['modeStandaloneMedia'] or diagnostics['modeStandaloneLegacy'])):raise ValueError('Inconsistent mode diagnostic')
 return {'state':'recorded','protocol':2,'checkedAt':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'checks':checks,'passed':sum(checks.values()),'complete':all(checks.values()),'audioPreview':payload.get('audioPreview',False),'exportsConfirmed':payload.get('exportsConfirmed',False),'modeDiagnostics':diagnostics}
def _write(root,name,report):
 p=Path(root)/name;t=p.with_suffix('.tmp');t.write_text(json.dumps(report));t.chmod(0o600);t.replace(p)
def valid(report):
 checks=report.get('checks',{})
 return report.get('state')=='recorded' and isinstance(checks,dict) and set(checks)==KEYS and all(type(v) is bool for v in checks.values()) and report.get('passed')==sum(checks.values()) and report.get('complete') is all(checks.values()) and isinstance(report.get('checkedAt'),str)
def preserve(root,report):
 if not valid(report):return
 if report.get('audioPreview') is True and all(report['checks'][k] for k in ('secure','iphone','confirmedReal')):
  _write(root,'pwa-device-audio-proof.json',report)
 if report.get('exportsConfirmed') is True and all(report['checks'][k] for k in ('secure','iphone','confirmedReal')):
  _write(root,'pwa-device-exports-proof.json',report)
 if report['complete']:
  _write(root,'pwa-device-standalone-proof.json',report)
 if report['complete'] and report.get('audioPreview') is True:
  _write(root,'pwa-device-verified.json',report)
def store(root,report):
 _write(root,'pwa-device-check.json',report);preserve(root,report)
def _read(root,name):
 p=Path(root)/name
 return json.loads(p.read_text()) if p.is_file() else {'state':'not_tested'}
def read(root,verified=False):
 return _read(root,'pwa-device-verified.json' if verified else 'pwa-device-check.json')
def proofs(root):
 return {'standalone':_read(root,'pwa-device-standalone-proof.json'),'audio':_read(root,'pwa-device-audio-proof.json'),'exports':_read(root,'pwa-device-exports-proof.json')}
