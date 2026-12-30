"""look: at an old picture, read the mapped memory again, wait, read, then map again.
fix: every picture is read through a second mapping of the same buffer."""
import sys
from pathlib import Path
p = Path(sys.argv[2]); t = p.read_text(encoding="utf-8")


def swap(old, new):
    global t
    assert t.count(old) == 1, (t.count(old), old)
    t = t.replace(old, new)


BODY = '''        let bytes = buffer.slice(..).get_mapped_range().to_vec();
'''
if sys.argv[1] == "fix":
    swap("    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {\n", '''    fn read(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
        self.read_once(buffer);
        self.read_once(buffer)
    }
    fn read_once(&self, buffer: &wgpu::Buffer) -> Vec<u8> {
''')
else:
    swap(BODY, BODY + '''        let want = MARK.load(Relaxed) as usize;
        if want > 0 && mark_of(&bytes) != want {
            let now = mark_of(&buffer.slice(..).get_mapped_range());
            std::thread::sleep(Duration::from_millis(200));
            let later = mark_of(&buffer.slice(..).get_mapped_range());
            eprintln!("WARPLAB MAPPED want={want} first={} same_mapping_again={now} same_mapping_after_200ms={later}", mark_of(&bytes));
        }
''')
p.write_text(t, encoding="utf-8", newline="\n")
