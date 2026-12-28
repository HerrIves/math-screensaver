import pathlib,sys
root=pathlib.Path(sys.argv[1])/'native/rust-prototype/src'
p=root/'main.rs';s=p.read_text()
def repl(a,b):
 global s
 assert s.count(a)==1,(a,s.count(a))
 s=s.replace(a,b)
candidate='let mut playback_clock' in s
repl('mod app;', '''fn r106_trace(msg: std::fmt::Arguments<'_>) {
    use std::io::Write;
    if let Ok(path)=std::env::var("R106_TRACE") {
        if let Ok(mut f)=std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _=writeln!(f,"{}",msg);
        }
    }
}
mod app;''')
repl('let mut frames = 0u64;','let mut frames = 0u64; let mut r106_last=Instant::now(); let mut r106_state=None;')
arg='scene_elapsed.as_secs_f32()' if candidate else 'start.elapsed().as_secs_f32()'
# rustfmt can wrap candidate expression: identify by exact snippet nearest prepare
if candidate:
 a=s.index('renderer.scene.prepare(\n')
 b=s.index('app.record_cache_update',a)
 part=s[a:b]
 assert part.count('scene_elapsed.as_secs_f32()')==1,part
 part=part.replace('scene_elapsed.as_secs_f32()','r106_scene_time')
 assert 'r106_scene_time' in part
 s=s[:a]+'let r106_scene_time='+arg+';\n                        '+part+s[b:]
else:
 repl('renderer.scene.prepare(\n                            &renderer.queue,','let r106_scene_time='+arg+';\n                        renderer.scene.prepare(\n                            &renderer.queue,')
 repl('start.elapsed().as_secs_f32(),\n                        );\n                        app.record_cache_update','r106_scene_time,\n                        );\n                        app.record_cache_update')
paused='app.paused' if candidate else 'false'
repl('frames += 1;\n                                let elapsed',f'''frames += 1;
                                let signature=(app.camera.follow,app.camera.auto_tracking(),{paused});
                                if r106_state != Some(signature) || r106_last.elapsed().as_millis()>=500 {{
                                    r106_trace(format_args!("PRESENT {{}} {{:.6}} {{:.9}} {{:.9}} {{:.9}} {{:.9}} {{:?}} {{}} {{}} {{:.6}}",frames,start.elapsed().as_secs_f64(),app.camera.phase,app.camera.yaw,app.camera.pitch,app.camera.zoom,signature.0,signature.1,signature.2,r106_scene_time));
                                    r106_state=Some(signature);r106_last=Instant::now();
                                }}
                                let elapsed''')
repl('app.measure_load = true;','app.measure_load = true; if std::env::var_os("R106_DIAGNOSTICS").is_some() { app.toggle_diagnostics(true); }')
p.write_text(s)
