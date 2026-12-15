<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Python modules as protoc writes them (spec 0563)

`shop/address_pb2.py.txt` and `shop/order_pb2.py.txt` are protoc's
Python output for the manual's v3 schema, made with libprotoc 36.2, then
renamed:

    protoc -I docs/manual/fixtures/proto/v3 --python_out=fdp-scan/tests/python \
        shop/address.proto shop/order.proto
    for f in fdp-scan/tests/python/shop/*_pb2.py; do mv "$f" "$f.txt"; done

They are data, kept byte for byte as protoc wrote them: named `.txt` so
that the Python linters, whose rules generated code doesn't follow, leave
them alone. The test zips them under their `.py` names, which is what
the walk reads.

They hold each file's `FileDescriptorProto` as a bytes literal, in the
form protoc has written since protobuf 3.20 (`AddSerializedFile(b'...')`).
`fdp-scan/tests/inflate.rs` zips them and checks that `--inflate` finds
both descriptors through the `py` layer. The older form
(`serialized_pb=_b('...')`) is written by the test itself.
