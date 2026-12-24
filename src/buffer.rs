pub(crate) struct SliceWriter<'a, T> {
    output: &'a mut [T],
    required: usize,
}

impl<'a, T> SliceWriter<'a, T> {
    pub(crate) const fn new(output: &'a mut [T]) -> Self {
        Self {
            output,
            required: 0,
        }
    }

    pub(crate) fn push(&mut self, value: T) {
        if self.required < self.output.len() {
            self.output[self.required] = value;
        }
        self.required += 1;
    }

    pub(crate) fn last_mut(&mut self) -> Option<&mut T> {
        self.required
            .checked_sub(1)
            .and_then(|index| self.output.get_mut(index))
    }

    #[cfg(any(feature = "shaping", verus_keep_ghost))]
    pub(crate) const fn required(&self) -> usize {
        self.required
    }

    #[cfg(any(feature = "shaping", verus_keep_ghost))]
    pub(crate) fn written_mut(&mut self) -> &mut [T] {
        let end = self.required.min(self.output.len());
        &mut self.output[..end]
    }

    pub(crate) fn finish(self) -> Result<&'a [T], usize> {
        if self.required > self.output.len() {
            Err(self.required)
        } else {
            Ok(&self.output[..self.required])
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/buffer.rs"]
mod tests;

#[cfg(kani)]
#[path = "../proofs/kani/buffer.rs"]
mod kani_proofs;
