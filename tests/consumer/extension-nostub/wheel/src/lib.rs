// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A wheel crate without pyo3-stub-gen (spec 0532, test plan 6).

use pyo3::prelude::*;

#[pymodule]
fn consumer_ext_nostub(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("LINKS", std::any::type_name::<prototext_core::RenderOpts>())?;
    Ok(())
}
