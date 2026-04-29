use std::hint::black_box;
use std::time::Instant;

use borsh::{from_slice, to_vec};
use vm_primitives::gvm::{PackedVmBytes, VmBytes};

const BENCHMARK_BUFFER_SIZE_IN_BYTES: usize = 0x1000;
const BENCHMARK_ITERATION_COUNT: usize = 100_000;
const BENCHMARK_WORD_GROUP_SIZE_IN_BYTES: usize = 32;
const BENCHMARK_ZERO_WINDOW_GROUP_COUNT: usize = 2;

#[derive(Clone, Copy, Debug)]
enum SizeExpectation {
    ShouldShrink,
    NoAssertion,
}

#[derive(Debug)]
struct BenchmarkInput {
    buffer_name: &'static str,
    bytes: Vec<u8>,
    size_expectation: SizeExpectation,
}

impl BenchmarkInput {
    fn new(buffer_name: &'static str, bytes: Vec<u8>, size_expectation: SizeExpectation) -> Self {
        Self {
            buffer_name,
            bytes,
            size_expectation,
        }
    }
}

#[derive(Debug)]
struct SizeBenchmarkRow {
    buffer_name: &'static str,
    codec_name: &'static str,
    size_in_bytes: usize,
    size_ratio_to_vm_in_percent: u32,
}

#[derive(Debug)]
struct TimingBenchmarkRow {
    buffer_name: &'static str,
    codec_name: &'static str,
    size_in_bytes: usize,
    size_ratio_to_vm_in_percent: u32,
    elapsed_in_micros: u128,
    display_time_ratio_to_vm_in_tenths: u32,
}

fn main() {
    let inputs = benchmark_inputs();
    let mut size_rows = Vec::new();
    let mut serialize_rows = Vec::new();
    let mut deserialize_rows = Vec::new();

    for input in &inputs {
        let vm_encoded = serialize_vm_bytes(input.bytes.as_slice());
        let packed_encoded = serialize_packed_vm_bytes(input.bytes.as_slice());

        assert_size_expectation_for_input(
            input.buffer_name,
            input.size_expectation,
            vm_encoded.len(),
            packed_encoded.len(),
        );

        let vm_serialize_elapsed_in_micros =
            benchmark_vm_bytes_serialize(input.bytes.as_slice(), BENCHMARK_ITERATION_COUNT);
        let packed_serialize_elapsed_in_micros =
            benchmark_packed_vm_bytes_serialize(input.bytes.as_slice(), BENCHMARK_ITERATION_COUNT);
        let vm_deserialize_elapsed_in_micros =
            benchmark_vm_bytes_deserialize(vm_encoded.as_slice(), BENCHMARK_ITERATION_COUNT);
        let packed_deserialize_elapsed_in_micros = benchmark_packed_vm_bytes_deserialize(
            packed_encoded.as_slice(),
            BENCHMARK_ITERATION_COUNT,
        );
        let packed_deserialize_into_slice_elapsed_in_micros =
            benchmark_packed_vm_bytes_deserialize_into_slice(
                packed_encoded.as_slice(),
                input.bytes.len(),
                BENCHMARK_ITERATION_COUNT,
            );

        size_rows.extend(build_size_rows(
            input.buffer_name,
            vm_encoded.len(),
            packed_encoded.len(),
        ));
        serialize_rows.extend(build_timing_rows(
            input.buffer_name,
            vm_encoded.len(),
            packed_encoded.len(),
            vm_serialize_elapsed_in_micros,
            packed_serialize_elapsed_in_micros,
        ));
        deserialize_rows.extend(build_deserialize_timing_rows(
            input.buffer_name,
            vm_encoded.len(),
            packed_encoded.len(),
            vm_deserialize_elapsed_in_micros,
            packed_deserialize_elapsed_in_micros,
            packed_deserialize_into_slice_elapsed_in_micros,
        ));
    }

    println!("size");
    print_size_table(&size_rows);
    println!("\nserialize");
    print_timing_table(&serialize_rows);
    println!("\ndeserialize");
    print_timing_table(&deserialize_rows);
}

fn benchmark_inputs() -> Vec<BenchmarkInput> {
    vec![
        BenchmarkInput::new(
            "full_zero",
            vec![0u8; BENCHMARK_BUFFER_SIZE_IN_BYTES],
            SizeExpectation::ShouldShrink,
        ),
        BenchmarkInput::new(
            "mixed_chunks_1k",
            mixed_chunks_buffer(),
            SizeExpectation::ShouldShrink,
        ),
        BenchmarkInput::new(
            "leading_zero_half",
            leading_zero_half_buffer(),
            SizeExpectation::ShouldShrink,
        ),
        BenchmarkInput::new(
            "trailing_zero_half",
            trailing_zero_half_buffer(),
            SizeExpectation::ShouldShrink,
        ),
        BenchmarkInput::new(
            "aligned_zero_windows_64b",
            repeating_zero_windows_buffer(9),
            SizeExpectation::ShouldShrink,
        ),
        BenchmarkInput::new(
            "misaligned_zero_windows_64b",
            repeating_zero_windows_buffer(6),
            SizeExpectation::NoAssertion,
        ),
        BenchmarkInput::new(
            "interleaved_00_00_11_11",
            interleaved_zero_and_data_buffer(),
            SizeExpectation::NoAssertion,
        ),
        BenchmarkInput::new(
            "full_data_11",
            vec![0x11u8; BENCHMARK_BUFFER_SIZE_IN_BYTES],
            SizeExpectation::NoAssertion,
        ),
    ]
}

fn mixed_chunks_buffer() -> Vec<u8> {
    let mut bytes = vec![0u8; BENCHMARK_BUFFER_SIZE_IN_BYTES];
    bytes[1024..2048].fill(0x11);
    bytes[3072..BENCHMARK_BUFFER_SIZE_IN_BYTES].fill(0x11);
    bytes
}

fn interleaved_zero_and_data_buffer() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(BENCHMARK_BUFFER_SIZE_IN_BYTES);
    let pattern_repeat_count = BENCHMARK_BUFFER_SIZE_IN_BYTES / 4;
    for _pattern_index in 0..pattern_repeat_count {
        bytes.extend_from_slice(&[0u8, 0, 0x11, 0x11]);
    }
    bytes
}

fn leading_zero_half_buffer() -> Vec<u8> {
    let mut bytes = vec![0u8; BENCHMARK_BUFFER_SIZE_IN_BYTES];
    bytes[BENCHMARK_BUFFER_SIZE_IN_BYTES / 2..].fill(0x11);
    bytes
}

fn trailing_zero_half_buffer() -> Vec<u8> {
    let mut bytes = vec![0x11u8; BENCHMARK_BUFFER_SIZE_IN_BYTES];
    bytes[BENCHMARK_BUFFER_SIZE_IN_BYTES / 2..].fill(0);
    bytes
}

// These windows exercise how the coarse raw scan reacts when short zero
// regions line up with, or miss, the future zero probe.
fn repeating_zero_windows_buffer(non_zero_group_count: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; BENCHMARK_BUFFER_SIZE_IN_BYTES];
    let non_zero_bytes = non_zero_group_count.saturating_mul(BENCHMARK_WORD_GROUP_SIZE_IN_BYTES);
    let zero_bytes =
        BENCHMARK_ZERO_WINDOW_GROUP_COUNT.saturating_mul(BENCHMARK_WORD_GROUP_SIZE_IN_BYTES);
    let mut offset_in_bytes = 0usize;

    while offset_in_bytes < bytes.len() {
        let non_zero_end_in_bytes = offset_in_bytes
            .saturating_add(non_zero_bytes)
            .min(bytes.len());
        bytes[offset_in_bytes..non_zero_end_in_bytes].fill(0x11);
        offset_in_bytes = non_zero_end_in_bytes;

        let zero_end_in_bytes = offset_in_bytes.saturating_add(zero_bytes).min(bytes.len());
        offset_in_bytes = zero_end_in_bytes;
    }

    bytes
}

fn serialize_vm_bytes(bytes: &[u8]) -> Vec<u8> {
    let vm_bytes = VmBytes::from(bytes);
    to_vec(&vm_bytes).expect("VmBytes benchmark serialization should succeed")
}

fn serialize_packed_vm_bytes(bytes: &[u8]) -> Vec<u8> {
    let packed_vm_bytes = PackedVmBytes::from(bytes);
    to_vec(&packed_vm_bytes).expect("PackedVmBytes benchmark serialization should succeed")
}

fn benchmark_vm_bytes_serialize(bytes: &[u8], iteration_count: usize) -> u128 {
    let vm_bytes = VmBytes::from(bytes);
    let start = Instant::now();
    for _iteration_index in 0..iteration_count {
        let encoded =
            to_vec(black_box(&vm_bytes)).expect("VmBytes benchmark serialization should succeed");
        black_box(encoded);
    }
    start.elapsed().as_micros()
}

fn benchmark_packed_vm_bytes_serialize(bytes: &[u8], iteration_count: usize) -> u128 {
    let packed_vm_bytes = PackedVmBytes::from(bytes);
    let start = Instant::now();
    for _iteration_index in 0..iteration_count {
        let encoded = to_vec(black_box(&packed_vm_bytes))
            .expect("PackedVmBytes benchmark serialization should succeed");
        black_box(encoded);
    }
    start.elapsed().as_micros()
}

fn benchmark_vm_bytes_deserialize(encoded: &[u8], iteration_count: usize) -> u128 {
    let start = Instant::now();
    for _iteration_index in 0..iteration_count {
        let decoded: VmBytes =
            from_slice(black_box(encoded)).expect("VmBytes benchmark deserialize should work");
        black_box(decoded);
    }
    start.elapsed().as_micros()
}

fn benchmark_packed_vm_bytes_deserialize(encoded: &[u8], iteration_count: usize) -> u128 {
    let start = Instant::now();
    for _iteration_index in 0..iteration_count {
        let decoded: PackedVmBytes = from_slice(black_box(encoded))
            .expect("PackedVmBytes benchmark deserialize should work");
        black_box(decoded);
    }
    start.elapsed().as_micros()
}

fn benchmark_packed_vm_bytes_deserialize_into_slice(
    encoded: &[u8],
    output_len_in_bytes: usize,
    iteration_count: usize,
) -> u128 {
    let mut output = vec![0u8; output_len_in_bytes];
    let start = Instant::now();
    for _iteration_index in 0..iteration_count {
        let mut reader = black_box(encoded);
        PackedVmBytes::deserialize_reader_into_slice(&mut reader, black_box(output.as_mut_slice()))
            .expect("PackedVmBytes benchmark slice deserialize should work");
        black_box(&output);
    }
    start.elapsed().as_micros()
}

fn assert_size_expectation_for_input(
    buffer_name: &str,
    size_expectation: SizeExpectation,
    vm_size_in_bytes: usize,
    packed_size_in_bytes: usize,
) {
    match size_expectation {
        SizeExpectation::ShouldShrink => {
            assert!(
                packed_size_in_bytes < vm_size_in_bytes,
                "PackedVmBytes should serialize smaller for {buffer_name}",
            );
        }
        SizeExpectation::NoAssertion => {}
    }
}

fn build_size_rows(
    buffer_name: &'static str,
    vm_size_in_bytes: usize,
    packed_size_in_bytes: usize,
) -> [SizeBenchmarkRow; 2] {
    [
        SizeBenchmarkRow {
            buffer_name,
            codec_name: "VmBytes",
            size_in_bytes: vm_size_in_bytes,
            size_ratio_to_vm_in_percent: 100,
        },
        SizeBenchmarkRow {
            buffer_name,
            codec_name: "PackedVmBytes",
            size_in_bytes: packed_size_in_bytes,
            size_ratio_to_vm_in_percent: size_ratio_to_vm_in_percent(
                packed_size_in_bytes,
                vm_size_in_bytes,
            ),
        },
    ]
}

fn build_timing_rows(
    buffer_name: &'static str,
    vm_size_in_bytes: usize,
    packed_size_in_bytes: usize,
    vm_elapsed_in_micros: u128,
    packed_elapsed_in_micros: u128,
) -> [TimingBenchmarkRow; 2] {
    [
        timing_row(
            buffer_name,
            "VmBytes",
            vm_size_in_bytes,
            vm_size_in_bytes,
            vm_elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
        timing_row(
            buffer_name,
            "PackedVmBytes",
            packed_size_in_bytes,
            vm_size_in_bytes,
            packed_elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
    ]
}

fn build_deserialize_timing_rows(
    buffer_name: &'static str,
    vm_size_in_bytes: usize,
    packed_size_in_bytes: usize,
    vm_elapsed_in_micros: u128,
    packed_elapsed_in_micros: u128,
    packed_into_slice_elapsed_in_micros: u128,
) -> [TimingBenchmarkRow; 3] {
    [
        timing_row(
            buffer_name,
            "VmBytes",
            vm_size_in_bytes,
            vm_size_in_bytes,
            vm_elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
        timing_row(
            buffer_name,
            "PackedVmBytes",
            packed_size_in_bytes,
            vm_size_in_bytes,
            packed_elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
        timing_row(
            buffer_name,
            "PackedVmBytes slice",
            packed_size_in_bytes,
            vm_size_in_bytes,
            packed_into_slice_elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
    ]
}

fn timing_row(
    buffer_name: &'static str,
    codec_name: &'static str,
    size_in_bytes: usize,
    vm_size_in_bytes: usize,
    elapsed_in_micros: u128,
    vm_elapsed_in_micros: u128,
) -> TimingBenchmarkRow {
    TimingBenchmarkRow {
        buffer_name,
        codec_name,
        size_in_bytes,
        size_ratio_to_vm_in_percent: size_ratio_to_vm_in_percent(size_in_bytes, vm_size_in_bytes),
        elapsed_in_micros,
        display_time_ratio_to_vm_in_tenths: time_ratio_to_vm_in_tenths(
            elapsed_in_micros,
            vm_elapsed_in_micros,
        ),
    }
}

fn size_ratio_to_vm_in_percent(size_in_bytes: usize, vm_size_in_bytes: usize) -> u32 {
    if vm_size_in_bytes == 0 {
        return 0;
    }

    let size_u64 = match u64::try_from(size_in_bytes) {
        Ok(n) => n,
        Err(_overflow) => return u32::MAX,
    };
    let vm_size_u64 = match u64::try_from(vm_size_in_bytes) {
        Ok(n) => n,
        Err(_overflow) => return u32::MAX,
    };

    let ratio = u128::from(size_u64)
        .saturating_mul(100)
        .saturating_div(u128::from(vm_size_u64));
    u32::try_from(ratio).unwrap_or(u32::MAX)
}

fn time_ratio_to_vm_in_tenths(elapsed_in_micros: u128, vm_elapsed_in_micros: u128) -> u32 {
    if vm_elapsed_in_micros == 0 {
        return 0;
    }

    let ratio = elapsed_in_micros
        .saturating_mul(10)
        .saturating_add(vm_elapsed_in_micros / 2)
        .saturating_div(vm_elapsed_in_micros);
    u32::try_from(ratio).unwrap_or(u32::MAX)
}

fn print_size_table(rows: &[SizeBenchmarkRow]) {
    let mut buffer_width = "buffer".len();
    let mut codec_width = "codec".len();
    let mut size_width = "size".len();
    let mut ratio_width = "size vs VmBytes".len();

    let formatted_rows: Vec<_> = rows
        .iter()
        .map(format_size_row)
        .inspect(|(row, size, ratio)| {
            buffer_width = buffer_width.max(row.buffer_name.len());
            codec_width = codec_width.max(row.codec_name.len());
            size_width = size_width.max(size.len());
            ratio_width = ratio_width.max(ratio.len());
        })
        .collect();

    let separator = format!(
        "{:-<buffer_width$}  {:-<codec_width$}  {:-<size_width$}  {:-<ratio_width$}",
        "", "", "", "",
    );

    println!(
        "{:<buffer_width$}  {:<codec_width$}  {:>size_width$}  {:>ratio_width$}",
        "buffer", "codec", "size", "size vs VmBytes",
    );
    println!("{separator}");

    for (row, size, ratio) in formatted_rows {
        println!(
            "{:<buffer_width$}  {:<codec_width$}  {:>size_width$}  {:>ratio_width$}",
            row.buffer_name, row.codec_name, size, ratio,
        );
    }
}

fn print_timing_table(rows: &[TimingBenchmarkRow]) {
    let mut buffer_width = "buffer".len();
    let mut codec_width = "codec".len();
    let mut size_width = "size".len();
    let mut size_ratio_width = "size vs VmBytes".len();
    let mut process_time_width = "process time".len();
    let mut time_ratio_width = "time vs VmBytes".len();

    let formatted_rows: Vec<_> = rows
        .iter()
        .map(format_timing_row)
        .inspect(|(row, size, size_ratio, process_time, time_ratio)| {
            buffer_width = buffer_width.max(row.buffer_name.len());
            codec_width = codec_width.max(row.codec_name.len());
            size_width = size_width.max(size.len());
            size_ratio_width = size_ratio_width.max(size_ratio.len());
            process_time_width = process_time_width.max(process_time.len());
            time_ratio_width = time_ratio_width.max(time_ratio.len());
        })
        .collect();

    let separator = format!(
        "{:-<buffer_width$}  {:-<codec_width$}  {:-<size_width$}  {:-<size_ratio_width$}  {:-<process_time_width$}  {:-<time_ratio_width$}",
        "", "", "", "", "", "",
    );

    println!(
        "{:<buffer_width$}  {:<codec_width$}  {:>size_width$}  {:>size_ratio_width$}  {:>process_time_width$}  {:>time_ratio_width$}",
        "buffer", "codec", "size", "size vs VmBytes", "process time", "time vs VmBytes",
    );
    println!("{separator}");

    for (row, size, size_ratio, process_time, time_ratio) in formatted_rows {
        println!(
            "{:<buffer_width$}  {:<codec_width$}  {:>size_width$}  {:>size_ratio_width$}  {:>process_time_width$}  {:>time_ratio_width$}",
            row.buffer_name, row.codec_name, size, size_ratio, process_time, time_ratio,
        );
    }
}

fn format_size_row(row: &SizeBenchmarkRow) -> (&SizeBenchmarkRow, String, String) {
    (
        row,
        format!("{} B", row.size_in_bytes),
        format!("{}%", row.size_ratio_to_vm_in_percent),
    )
}

fn format_timing_row(
    row: &TimingBenchmarkRow,
) -> (&TimingBenchmarkRow, String, String, String, String) {
    (
        row,
        format!("{} B", row.size_in_bytes),
        format!("{}%", row.size_ratio_to_vm_in_percent),
        format!("{} us", row.elapsed_in_micros),
        format_tenths_ratio(row.display_time_ratio_to_vm_in_tenths),
    )
}

fn format_tenths_ratio(ratio_in_tenths: u32) -> String {
    let whole = ratio_in_tenths / 10;
    let fractional = ratio_in_tenths % 10;
    format!("{whole}.{fractional}x")
}
