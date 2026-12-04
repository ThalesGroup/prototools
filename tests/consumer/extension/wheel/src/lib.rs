// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A consumer's extension built by maturin, linking ours (spec 0527, test
//! plan 2).

use pyo3::prelude::*;

#[pymodule]
fn consumer_ext_wheel(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("LINKS", std::any::type_name::<prototext_core::RenderOpts>())?;
    Ok(())
}
