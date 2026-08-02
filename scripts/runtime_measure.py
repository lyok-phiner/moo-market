#!/usr/bin/env python3
"""Process/thread runtime counter sampler; emits CSV without private payloads."""
import argparse, os, time
p=argparse.ArgumentParser(); p.add_argument('pid',type=int); p.add_argument('--duration',type=float,default=60); p.add_argument('--interval',type=float,default=1); p.add_argument('--output',required=True); a=p.parse_args()
def read(pid):
    st=open(f'/proc/{pid}/stat').read().split(); status={}
    for line in open(f'/proc/{pid}/status'):
        if ':' in line: k,v=line.split(':',1); status[k]=v.strip()
    io={}
    try:
      for line in open(f'/proc/{pid}/io'):
        if ':' in line: k,v=line.split(':',1); io[k]=int(v)
    except OSError: pass
    return int(st[13])+int(st[14]), int(st[19]), int(status.get('VmRSS','0 kB').split()[0]), int(status.get('voluntary_ctxt_switches','0')), int(status.get('nonvoluntary_ctxt_switches','0')), io.get('syscr',0)+io.get('syscw',0), len(os.listdir(f'/proc/{pid}/task'))
with open(a.output,'w') as f:
 f.write('wall,pid,cpu_pct,rss_kb,threads,voluntary_ctx_per_sec,nonvoluntary_ctx_per_sec,io_ops_per_sec\n')
 prev=None; prevt=None; hz=os.sysconf(os.sysconf_names['SC_CLK_TCK'])
 end=time.monotonic()+a.duration
 while time.monotonic()<end and os.path.exists(f'/proc/{a.pid}'):
  now=time.monotonic(); cur=read(a.pid)
  if prev is not None:
   dt=now-prevt; cpu=(cur[0]-prev[0])/hz/dt*100; v=(cur[3]-prev[3])/dt; nv=(cur[4]-prev[4])/dt; io=(cur[5]-prev[5])/dt
   f.write(f'{time.time():.3f},{a.pid},{cpu:.3f},{cur[2]},{cur[6]},{v:.2f},{nv:.2f},{io:.2f}\n'); f.flush()
  prev,prevt=cur,now; time.sleep(a.interval)
