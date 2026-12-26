import os
from urllib.parse import urlparse
def settings(env=os.environ):
 port=int(env.get('JWVD_PWA_PORT','18420'))
 if not 1024<=port<=65535:raise ValueError('Invalid port')
 local=f'http://127.0.0.1:{port}'
 origin=env.get('JWVD_PWA_ORIGIN',local).rstrip('/')
 p=urlparse(origin)
 if origin!=local and (p.scheme!='https' or not p.hostname or p.username or p.password or p.path or p.params or p.query or p.fragment):raise ValueError('Invalid private HTTPS origin')
 if p.port is not None and not 1<=p.port<=65535:raise ValueError('Invalid origin port')
 return port,origin,local
