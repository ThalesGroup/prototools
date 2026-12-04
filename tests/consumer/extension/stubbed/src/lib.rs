// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A consumer's cdylib extension linking ours (spec 0527, test plan 1).

use pyo3::prelude::*;

#[pymodule]
fn consumer_ext_stubbed(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("LINKS", std::any::type_name::<prototext_core::RenderOpts>())?;
    Ok(())
}
