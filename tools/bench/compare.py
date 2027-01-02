"""Checked multi-language microbenchmark. Saves raw, separately timed observations."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import time

HERE = Path(__file__).resolve().parent
SOURCES = HERE / 'sources'
WORKLOADS = {'fib': 2000000, 'prime': 30000, 'sort': 2500,
             'matrix': 70, 'string': 100000, 'file': 500}

def read_optional(path):
    try: return Path(path).read_text().strip()
    except OSError: return None

def host():
    cpu = read_optional('/proc/cpuinfo')
    return dict(platform=platform.platform(), cpu=next((line.split(':',1)[1].strip() for line in cpu.splitlines() if line.startswith('model name')),None) if cpu else None,
      loadavg=os.getloadavg(), governor=read_optional('/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor'),
      frequency_khz=read_optional('/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq'),
      temperature_millic=read_optional('/sys/class/thermal/thermal_zone0/temp'),
      power_profile=read_optional('/sys/firmware/acpi/platform_profile'))

MEASURE = None

def capture(cmd,cwd):
    if MEASURE is None: raise RuntimeError('measurement helper not ready')
    with tempfile.TemporaryDirectory(dir=cwd) as td:
        out=Path(td)/'out'
        err=Path(td)/'err'
        measured=subprocess.check_output([MEASURE,out,err,*map(str,cmd)],cwd=cwd,text=True)
        wall,rss,status=map(int,measured.split())
        stdout=out.read_text(errors='replace').strip() if out.exists() else ''
        stderr=err.read_text(errors='replace').strip() if err.exists() else ''
    if status: raise RuntimeError(f'{cmd[0]} exit {status}: {stderr[:1000]}')
    return dict(wall_us=wall,rss_kib=rss,output=stdout)

def stats(samples):
    ordered=sorted(samples)
    return dict(median=statistics.median(ordered),p95=ordered[math.ceil(.95*len(ordered))-1],
      stdev=statistics.stdev(ordered) if len(ordered)>1 else 0)

def oracle(mode,n,file_bytes):
    if mode=='startup': return 42
    if mode=='fib':
        a,b=0,1
        for _ in range(n): a,b=b,(a+b)%1000000007
        return a
    if mode=='prime': return sum(all(x%d for d in range(2,math.isqrt(x)+1)) for x in range(2,n+1))
    if mode=='sort':
        seed=1;a=[]
        for _ in range(n):
            seed=(seed*1664525+1013904223)%2147483647;a.append(seed%100000)
        return sum(v*(i+1) for i,v in enumerate(sorted(a)))%1000000007
    if mode=='matrix':
        return sum(sum(((i+3*k)%17)*((7*k+j)%19) for k in range(n))*(i*n+j+1)
          for i in range(n) for j in range(n))%1000000007
    if mode=='string': return 20*n
    if mode=='file': return len(file_bytes)*n

def tool_versions(k,nasm):
    result={}
    for name,cmd in {'nasm':[nasm,'-v'],'gcc':['gcc','--version'],'clang':['clang','--version'],
      'g++':['g++','--version'],'rustc':['rustc','--version'],'go':['go','version'],
      'python':['python3','--version'],'node':['node','--version'],'kurumi':[k,'version']}.items():
        try: result[name]=subprocess.check_output(cmd,text=True,stderr=subprocess.STDOUT).splitlines()[0]
        except (OSError,subprocess.CalledProcessError): result[name]=None
    return result

def plans(k,nasm):
    return {
      'assembly-default':('asm',[nasm,'-felf64','bench.asm','-o','bench.o'],['gcc','-no-pie','bench.o','-o','bench'],['fib','prime']),
      'gcc-O0':('c',['gcc','-std=c11','-O0','bench.c','-o','bench'],None,None),
      'gcc-O2':('c',['gcc','-std=c11','-O2','bench.c','-o','bench'],None,None),
      'clang-O0':('c',['clang','-std=c11','-O0','bench.c','-o','bench'],None,None),
      'clang-O2':('c',['clang','-std=c11','-O2','bench.c','-o','bench'],None,None),
      'cpp-O0':('c',['g++','-x','c++','-std=c++17','-O0','bench.c','-o','bench'],None,None),
      'cpp-O2':('c',['g++','-x','c++','-std=c++17','-O2','bench.c','-o','bench'],None,None),
      'rust-debug':('rs',['rustc','-C','opt-level=0','bench.rs','-o','bench'],None,None),
      'rust-O2':('rs',['rustc','-C','opt-level=2','bench.rs','-o','bench'],None,None),
      'go-default':('go',['go','build','-o','bench','bench.go'],None,None),
      'python':('py',None,None,None),'node':('js',None,None,None),
      'kurumi-debug':('krm',[k,'build','bench.krm'],None,None),
      'kurumi-release':('krm',[k,'build','--release','bench.krm'],None,None)}

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--output',type=Path,required=True)
    ap.add_argument('--repeats',type=int,default=9)
    ap.add_argument('--scale',type=float,default=1.0,help='Use below 1 only for smoke tests')
    ap.add_argument('--reverse-order',action='store_true',help='Counterbalance language order')
    ap.add_argument('--nasm',default=os.getenv('KURUMI_NASM','nasm'))
    ap.add_argument('--kurumi',default=str(HERE.parents[1]/'target/release/kurumi'))
    args=ap.parse_args()
    if args.repeats<3 or args.scale<=0: ap.error('repeats >= 3 and positive scale required')
    workloads={name:max(2,int(n*args.scale)) for name,n in WORKLOADS.items()}
    file_bytes=(b'KurumiBench01234'*1024)
    result=dict(schema=2,host_before=host(),tool_versions=tool_versions(args.kurumi,args.nasm),
      kurumi_binary_sha256=hashlib.sha256(Path(args.kurumi).read_bytes()).hexdigest(),
      workloads=workloads,source_sha256={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(SOURCES.glob('bench.*')) + [SOURCES/'measure.c']},
      repeats=args.repeats,reverse_order=args.reverse_order,expected={mode:oracle(mode,n,file_bytes) for mode,n in workloads.items()},results={})
    result['expected']['startup']=42
    with tempfile.TemporaryDirectory() as td:
      work=Path(td)
      global MEASURE
      MEASURE=str(work/'measure')
      subprocess.run(['gcc','-std=c11','-O2',str(SOURCES/'measure.c'),'-o',MEASURE],check=True)
      (work/'payload.txt').write_bytes(file_bytes)
      for name,(suffix,build,link,supported) in (list(plans(args.kurumi,args.nasm).items())[::-1] if args.reverse_order else plans(args.kurumi,args.nasm).items()):
        item=dict(source=f'bench.{suffix}',compile_command=build,link_command=link,status='pending',compile_us=[],samples={})
        result['results'][name]=item
        shutil.copy(SOURCES/f'bench.{suffix}',work/f'bench.{suffix}')
        try:
          if build:
            for _ in range(2):
              (work/'bench').unlink(missing_ok=True)
              compile_result=capture(build,work)
              link_result=capture(link,work) if link else None
              item['compile_us'].append(compile_result['wall_us']+(link_result['wall_us'] if link_result else 0))
          item['binary_bytes']=(work/'bench').stat().st_size if build else None
          if not build:
            command=['python3',f'bench.{suffix}'] if name=='python' else ['node',f'bench.{suffix}']
          else: command=[str(work/'bench')]
          for mode in ['startup',*workloads]:
            if supported and mode!='startup' and mode not in supported:
              item['samples'][mode]=dict(status='unsupported',reason='assembly comparison limited to equivalent low-level integer algorithms')
              continue
            n=workloads.get(mode,0)
            rows=[]
            for _ in range(args.repeats):
              measurement=capture([*command,mode,str(n),str(work/'payload.txt')],work)
              fields=measurement.pop('output').split()
              if len(fields)!=2 or int(fields[0])!=result['expected'][mode] or int(fields[1])<0:
                raise ValueError(f'{name}/{mode}: invalid output {fields}')
              measurement['algorithm_us']=int(fields[1]);rows.append(measurement)
            item['samples'][mode]=dict(status='pass',raw=rows,
              wall_us=stats([r['wall_us'] for r in rows]),
              algorithm_us=stats([r['algorithm_us'] for r in rows]),
              peak_rss_kib=stats([r['rss_kib'] for r in rows]))
          item['status']='pass'
          if build: item['compile_summary_us']=stats(item['compile_us'])
        except (OSError,RuntimeError,ValueError) as exc: item.update(status='failed',reason=str(exc)[:1200])
    result['host_after']=host()
    args.output.parent.mkdir(parents=True,exist_ok=True)
    args.output.write_text(json.dumps(result,indent=2)+'\n')
    print(args.output)
    if any(v['status']=='failed' for v in result['results'].values()): raise SystemExit(1)

if __name__=='__main__': main()
