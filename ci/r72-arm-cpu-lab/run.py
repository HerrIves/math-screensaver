"""ARM Linux CPU-only supplemental diagnostic, separate from required gate."""
import argparse,hashlib,importlib.util,json,math,os,platform,shutil,statistics,subprocess,sys,time
from pathlib import Path
D=Path(__file__).parent.resolve();p=argparse.ArgumentParser();p.add_argument('--experiment',choices=['c1','inline','combined'],required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args();out=a.out.resolve();out.mkdir(parents=True,exist_ok=False)
repo=D.parent.parent.resolve();base='e9e7aa2a6dd2b52e2a0400e9f177862e37166455';head={'c1':'726d80677590b888f710de17927dc8050b181017','inline':'3f744d5ebe2371da9576db3a50c3059d10dbc545','combined':'85527e188e31135b98dc838ea5e0ae346ff94c76'}[a.experiment];blobs={base:'206493ef5b3f2cfd9d5e0fb666a67381a073c8e1',head:{'c1':'fb2ee7f96bbb0f357de84d68c45d304454472d3f','inline':'3cf71b85babbac63195b95bff690420bf54d7d8b','combined':'6929262239000ff70902d448178b338ff50df8ac'}[a.experiment]};src=out/'source';target=out/'target';bins=out/'bins';bins.mkdir();logs=out/'logs';logs.mkdir()
assert platform.machine()=='aarch64',platform.machine()
def cmd(args,cwd=repo,log=None,env=None):
 if log:
  with log.open('wb') as f:subprocess.run(args,cwd=cwd,check=True,stdout=f,stderr=subprocess.STDOUT,env=env)
  return None
 return subprocess.check_output(args,cwd=cwd,text=True,env=env).strip()
def git(*args,cwd=repo):return cmd(['git',*args],cwd)
def digest(x):return hashlib.sha256(x.read_bytes()).hexdigest()
receipt={'experiment':a.experiment,'scope':'CPU-only diagnostic; no GPU/real M2/full app gate claim','architecture':platform.machine(),'os':platform.platform(),'cpu':Path('/proc/cpuinfo').read_text(),'affinity':sorted(os.sched_getaffinity(0)),'rust':cmd(['rustc','+1.101.0','-Vv']),'cargo':cmd(['cargo','+1.101.0','-V']),'base':base,'candidate':head,'gpu_blobs':blobs,'source_original_harness_sha256':digest(D/'append-harness-original.rs'),'sources':{},'binaries':{},'aa':[],'ab':[],'allocations':{},'validation':{}}
def save():(out/'receipt.json').write_text(json.dumps(receipt,indent=2))
save();gatefile=out/'perf_gate.py';gatefile.write_text(git('show',base+':ci/perf_gate.py')+'\n');spec=importlib.util.spec_from_file_location('gate',gatefile);gate=importlib.util.module_from_spec(spec);spec.loader.exec_module(gate)
# Same CPU affinity, same absolute source path/target, exact revision and locked compiler.
cpus=sorted(os.sched_getaffinity(0));assert len(cpus)>=2;pin=str(cpus[0]);receipt['pinned_cpu']=pin
buildenv={**os.environ,'CARGO_TARGET_DIR':str(target),'CARGO_BUILD_JOBS':'4'}
for label,rev in [('base',base),('candidate',head)]:
 assert git('cat-file','-t',rev)=='commit'
 git('worktree','add','--detach',str(src),rev)
 try:
  assert git('rev-parse','HEAD',cwd=src)==rev
  gpu=src/'native/rust-prototype/src/gpu.rs';assert git('hash-object',str(gpu),cwd=src)==blobs[rev]
  work=src/'native/rust-prototype';receipt['sources'][label]={'tree':git('rev-parse','HEAD^{tree}',cwd=src),'gpu_sha256':digest(gpu),'lock_sha256':digest(work/'Cargo.lock')}
  if a.experiment=='combined':
   shader=work/'src/trefoil.wgsl';shader_blob=git('hash-object',str(shader),cwd=src);assert shader_blob==('8edd1b5337948bb0c8517f22a3fc5b0cbd193f83' if label=='base' else '8076f7e5dee147eb12797839c215c88effe15847');receipt['sources'][label]['shader_blob']=shader_blob;receipt['sources'][label]['shader_sha256']=digest(shader)
  if label=='candidate':
   # Existing exact differential tests, no GPU context needed. Do not run full GPU suite here.
   test='expired_prefix_pruning' if a.experiment in ('c1','combined') else 'rolling_append_storage_boundary_preserves_exact_sample_order'
   log=logs/'candidate-differential-tests.log';cmd(['cargo','+1.101.0','test','--release','--locked','--bin','math-saver-native',test,'--','--test-threads=1'],work,log,buildenv)
   txt=log.read_text();assert 'test result: ok.' in txt and (('3 passed' in txt) if a.experiment in ('c1','combined') else ('1 passed' in txt)),txt[-4000:];receipt['validation']['differential_tests']=txt.splitlines()[-4:];save()
   if a.experiment=='combined':
    silver=logs/'combined-silver-numeric-test.log';cmd(['cargo','+1.101.0','test','--release','--locked','--bin','math-saver-native','silver_material_early_fragment_discard_is_conservative','--','--test-threads=1'],work,silver,buildenv)
    result=silver.read_text();assert 'test result: ok.' in result and '1 passed' in result,result[-4000:];receipt['validation']['silver_numeric_test']=result.splitlines()[-4:];save()
  adapter='inline' if label=='candidate' and a.experiment=='inline' else 'vec'
  for mode in ('timed','alloc'):
   assert git('hash-object',str(gpu),cwd=src)==blobs[rev]
   cmd([sys.executable,str(D/'prepare.py'),str(src),adapter,mode],repo,logs/f'{label}-{mode}-prepare.log')
   cmd(['cargo','+1.101.0','build','--release','--locked','--bin','r72-arm-cpu'],work,logs/f'{label}-{mode}-build.log',buildenv)
   dest=bins/f'{label}-{mode}';shutil.copy2(target/'release/r72-arm-cpu',dest);receipt['binaries'][f'{label}-{mode}']=digest(dest);save()
   git('restore','native/rust-prototype/src/gpu.rs',cwd=src)
   (work/'src/r72_arm_append.rs').unlink();(work/'src/bin/r72-arm-cpu.rs').unlink()
 finally:git('worktree','remove','--force',str(src))
assert receipt['sources']['base']['lock_sha256']==receipt['sources']['candidate']['lock_sha256']
expected={}
def raw(label,mode,tag,verify=False):
 env={**os.environ};env.pop('R72_UPLOAD_PATH',None)
 if verify:env['R72_UPLOAD_PATH']=str(out/f'{label}-uploads.bin')
 executable=bins/f'{label}-{mode}';file=logs/f'{tag}.log';start=time.monotonic()
 with file.open('wb') as f:
  child=subprocess.Popen(['taskset','-c',pin,str(executable)],stdout=f,stderr=subprocess.STDOUT,env=env);_,status,ru=os.wait4(child.pid,0);elapsed=time.monotonic()-start;child.returncode=os.waitstatus_to_exitcode(status)
 assert child.returncode==0,(tag,file.read_text()[-4000:]);rows={};metrics={}
 for line in file.read_text().splitlines():
  if not line.startswith('R72_PATHCACHE '):continue
  val=json.loads(line.split(' ',1)[1]);i=val['id'];assert i not in rows;rows[i]=val;cnt=val['counts']
  if i not in expected:expected[i]=cnt
  assert cnt==expected[i],(i,cnt,expected[i]);assert cnt['small_appends']>0 and cnt['fine_pruned']>0 and cnt['coarse_pruned']>0
  for group,values in val['ms'].items():
   if values:
    assert all(v>0 and math.isfinite(v) for v in values)
    for suffix,v in [('p50_ms',gate.percentile(values,.5)),('p95_ms',gate.percentile(values,.95)),('sum_ms',sum(values))]:metrics[f'{i}/{group}_{suffix}']=v
   if mode=='alloc':assert len(val['alloc'].get(group,[]))==len(values)
  if mode=='timed':assert not val['alloc']
 assert len(rows)==4
 metrics.update({'append_process/cpu_seconds':ru.ru_utime+ru.ru_stime,'append_process/rss_kib':ru.ru_maxrss,'append_process/wall_seconds':elapsed})
 return {'adapter':'ARM CPU PathCache; no GPU','metrics':metrics,'records':rows,'process':{'user_seconds':ru.ru_utime,'system_seconds':ru.ru_stime,'peak_rss_kib':ru.ru_maxrss,'wall_seconds':elapsed}}
# Exact output byte validation is separate from timing; dumps include every upload slot,
# count, f32 bytes, offset and full flag for the full 4-case sequence.
for label in ('base','candidate'):
 result=raw(label,'timed',f'{label}-byte-validation',True);f=out/f'{label}-uploads.bin';receipt['validation'][label]={'bytes':f.stat().st_size,'sha256':digest(f),'counts':{k:v['counts'] for k,v in result['records'].items()}}
cmd(['cmp',str(out/'base-uploads.bin'),str(out/'candidate-uploads.bin')]);receipt['validation']['upload_bytes_equal']=True
# Identical byte streams compared directly; keep hashes/size to avoid large redundant artifact.
(out/'base-uploads.bin').unlink();(out/'candidate-uploads.bin').unlink();save()
# Allocation accounting twice per revision; exact repeated counts; no times used for grading.
for label in ('base','candidate'):
 runs=[raw(label,'alloc',f'{label}-allocation-{i+1}') for i in range(2)]
 records=[{k:v['alloc'] for k,v in x['records'].items()} for x in runs];assert records[0]==records[1],(label,'non-deterministic allocation counts')
 receipt['allocations'][label]={'raw':records,'totals':{case:{group:[sum(v[i] for v in data) for i in range(4)] for group,data in groups.items()} for case,groups in records[0].items()},'fields':['alloc_calls','requested_alloc_realloc_bytes','realloc_calls','dealloc_calls']};save()
# Three A/A, then all five counterbalanced AB A/B blocks; do not extend/retry based on results.
for phase,count in [('aa',3),('ab',5)]:
 for i in range(count):
  block=[];receipt[phase].append(block)
  for j,label in enumerate(gate.block_order(i)):
   tag=f'{phase}-{i+1}-{j+1}-{label}';result=raw('base' if phase=='aa' else label,'timed',tag);block.append({'variant':label,'label':tag,'result':result});print(tag,result['metrics']['append_process/rss_kib'],flush=True);save()
cal=gate.calibrate_blocks(receipt['aa']);summary=gate.compare_calibrated(receipt['ab'],cal)
for metric,v in summary.items():
 ratios=[math.log(statistics.median(x['base'])/statistics.median(x['candidate'])) for x in v['blocks']];lim=cal[metric]['log_envelope'];v['mirrored_improvement_signal']=math.log(v['baseline']/v['candidate'])>lim and sum(x>0 for x in ratios)>=4 and sum(min(x['base'])>max(x['candidate']) for x in v['blocks'])>=3 and sum(x>lim for x in ratios)>=3
 print(metric,round(v['delta_percent'],3),round(cal[metric]['resolution_percent'],3),v['verdict'],v['mirrored_improvement_signal'],flush=True)
receipt.update(calibration=cal,summary=summary);save()
# Complete valid diagnostic, not a resource pass: classify and preserve all results, including confirmed growth.
print('R72_ARM_COMPLETE '+json.dumps({'experiment':a.experiment,'summary_counts':{k:sum(v['verdict']==k for v in summary.values()) for k in set(v['verdict'] for v in summary.values())},'upload_bytes_equal':True,'allocations':{k:v['totals'] for k,v in receipt['allocations'].items()}}),flush=True)
