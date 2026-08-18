#!/usr/bin/env python3
"""P058 RC-B..E real-Kitty transaction and picker gate."""
from __future__ import annotations
import argparse, json, os, pathlib, re, subprocess, time
from datetime import datetime, timezone
ROOT=pathlib.Path(__file__).resolve().parents[1]
KITTY=os.environ.get("KITTY_BIN","kitty")
def k(sock,*args): return subprocess.run([KITTY,"@","--to",f"unix:{sock}",*args],cwd=ROOT,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,check=False)
def main():
 ap=argparse.ArgumentParser(); ap.add_argument("--kitty-socket",required=True); ap.add_argument("--daemon-socket",default="/tmp/moo.sock"); ap.add_argument("--output",required=True); a=ap.parse_args()
 out=pathlib.Path(a.output); out.mkdir(parents=True,exist_ok=True)
 settings=out/"semantic_settings.json"; settings.write_text(json.dumps({"version":2,"rs_benchmark":None,"relative_strength":{"default_benchmark":"US.IGV","symbol_benchmarks":{"US.GTLB":"US.SPY"}}},indent=2)+"\n")
 runs=[]
 def launch(name):
  rd=out/name; rd.mkdir(exist_ok=True); trace=rd/"tui.stderr"; pid=rd/"tui.pid"
  cmd=f"printf '%s\\n' $$ > {pid}; exec {ROOT}/target/debug/moo-tui --mode live --group RustTest --socket {a.daemon_socket}"
  k(a.kitty_socket,"launch","--type=os-window","--title",f"p058-{name}","--cwd",str(ROOT),"--env","TERM=xterm-kitty","--env","MOO_INPUT_TRACE=1","--env","MOO_TIMELINE_REFRESH_TRACE=1","--env","MOO_STDOUT_TRACE=1","--env",f"MOO_SEMANTIC_SETTINGS_PATH={settings}","bash","-lc",f"{cmd} 2>{trace}")
  return rd,trace,pid
 def wait8(trace,timeout=180):
  end=time.monotonic()+timeout
  while time.monotonic()<end:
   t=trace.read_text(errors="replace") if trace.exists() else ""
   if len(re.findall(r'stage="FIRST_VISIBLE"',t))>=8:return t
   time.sleep(.25)
  return trace.read_text(errors="replace") if trace.exists() else ""
 def send(title,*keys):
  for key in keys: k(a.kitty_socket,"send-key","--match",f"title:{title}",key); time.sleep(.2)
 def quit(title): send(title,"q"); time.sleep(2)
 # RC-B: restored persisted GTLB->SPY and baseline visibility.
 rd,tr,pid=launch("rc-b"); t=wait8(tr); (rd/"terminal.txt").write_text(k(a.kitty_socket,"get-text","--match", "title:p058-rc-b","--extent=all").stdout)
 runs.append({"gate":"RC-B","first_visible":len(re.findall(r'stage="FIRST_VISIBLE"',t)),"settings":settings.read_text()}); quit("p058-rc-b")
 # RC-C: same daemon relaunch, same isolated settings path.
 rd,tr,pid=launch("rc-c"); t=wait8(tr); runs.append({"gate":"RC-C","first_visible":len(re.findall(r'stage="FIRST_VISIBLE"',t)),"settings":settings.read_text()}); quit("p058-rc-c")
 # RC-D: picker starts at persisted SPY. Up selects QQQ, Enter commits; reopen,
 # down selects SPY, Enter commits back. The app's transaction traces are the
 # authoritative candidate/commit/provenance evidence.
 rd,tr,pid=launch("rc-d"); t=wait8(tr); send("p058-rc-d","b","up","enter"); time.sleep(4); send("p058-rc-d","b","down","enter"); time.sleep(5); t=tr.read_text(errors="replace"); (rd/"transaction-trace.txt").write_text(t); runs.append({"gate":"RC-D","first_visible":len(re.findall(r'stage="FIRST_VISIBLE"',t)),"candidate_validation_true":len(re.findall(r'candidate_validation=true',t)),"commits":re.findall(r'event="RUNTIME_COMMIT_ACCEPTED"[^\n]*',t),"effective_after":re.findall(r'event="EFFECTIVE_BENCHMARK_AFTER_COMMIT"[^\n]*',t),"settings":settings.read_text()}); quit("p058-rc-d")
 # RC-E: picker context capture and clean close. Reopen, capture Kitty text,
 # then cancel and capture the restored frame.
 rd,tr,pid=launch("rc-e"); t=wait8(tr); send("p058-rc-e","b"); time.sleep(1); (rd/"picker.txt").write_text(k(a.kitty_socket,"get-text","--match","title:p058-rc-e","--extent=all").stdout); send("p058-rc-e","esc"); time.sleep(1); (rd/"after-close.txt").write_text(k(a.kitty_socket,"get-text","--match","title:p058-rc-e","--extent=all").stdout); runs.append({"gate":"RC-E","first_visible":len(re.findall(r'stage="FIRST_VISIBLE"',t)),"picker_contains_gtlb": "US.GTLB" in (rd/"picker.txt").read_text(),"picker_contains_spy": "US.SPY" in (rd/"picker.txt").read_text(),"picker_contains_override":"symbol override" in (rd/"picker.txt").read_text(),"picker_contains_igv":"US.IGV" in (rd/"picker.txt").read_text(),"clean_close_no_picker":"Benchmark" not in (rd/"after-close.txt").read_text(),"settings":settings.read_text()}); quit("p058-rc-e")
 (out/"summary.json").write_text(json.dumps({"daemon_pid":None,"settings_path":str(settings),"runs":runs},indent=2)+"\n"); print(out); return 0 if all(x["first_visible"]>=8 for x in runs) and runs[-1]["picker_contains_gtlb"] else 1
if __name__=="__main__": raise SystemExit(main())
