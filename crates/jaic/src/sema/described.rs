//! The processor a plain `#run` describes, from the program's target and build options.
use super::Compiler;
use crate::interp::processor::Processor;
use crate::target::TargetOs;

impl Compiler {
    /// The processor of the program being built; `None` when it is built for this machine's own.
    pub(super) fn described_processor(&self) -> Option<Processor> {
        let (cpu, features) = self
            .ct
            .interp
            .workspaces()
            .and_then(|shared| crate::build::processor_setting(&shared, self.meta.workspace))
            .unwrap_or_default();
        let apple = matches!(self.options.os, TargetOs::MacOS | TargetOs::IOS);

        Processor::described(apple, &cpu, &features)
    }
}
