use super::*;
pub(super) struct Check;
impl Rule for Check {
    fn run(&self, f: &File, p: &Params, out: &mut Vec<Value>) -> Result<()> {
        if let Some(limit) = p.lines.filter(|n| f.lines > *n) {
            out.push(warn(
                f,
                "max_file_lines",
                limit + 1,
                1,
                0,
                &format!("File exceeds {limit} physical lines."),
            ))
        }
        Ok(())
    }
}
