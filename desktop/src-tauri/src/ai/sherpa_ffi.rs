#![allow(dead_code, non_camel_case_types)]

use std::ffi::{c_char, c_float, c_void, CStr, CString};
use std::mem;
use std::ptr;

use anyhow::{anyhow, Result};

// ============================================================================
// Exact #[repr(C)] definitions from sherpa-onnx v2.0.4 c-api.h (CUDA 12 + cuDNN 9)
// ============================================================================

#[repr(C)]
struct SherpaOnnxFeatureConfig {
    sample_rate: i32,
    feature_dim: i32,
}

#[repr(C)]
struct SherpaOnnxHomophoneReplacerConfig {
    dict_dir: *const c_char,
    lexicon: *const c_char,
    rule_fsts: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineCtcFstDecoderConfig {
    graph: *const c_char,
    max_active: i32,
}

#[repr(C)]
struct SherpaOnnxKaldiModelConfig {
    model_dir: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineTransducerModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    joiner: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineParaformerModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineNemoEncDecCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineWhisperModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    task: *const c_char,
    tail_paddings: i32,
    enable_token_timestamps: i32,
    enable_segment_timestamps: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineCanaryModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    src_lang: *const c_char,
    tgt_lang: *const c_char,
    use_pnc: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineCohereTranscribeModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
    language: *const c_char,
    use_punct: i32,
    use_itn: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineFireRedAsrModelConfig {
    encoder: *const c_char,
    decoder: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineFireRedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineW2vBertCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineMoonshineModelConfig {
    preprocessor: *const c_char,
    encoder: *const c_char,
    uncached_decoder: *const c_char,
    cached_decoder: *const c_char,
    merged_decoder: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineTdnnModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineLMConfig {
    model: *const c_char,
    scale: c_float,
}

#[repr(C)]
struct SherpaOnnxOfflineSenseVoiceModelConfig {
    model: *const c_char,
    language: *const c_char,
    use_itn: i32,
}

#[repr(C)]
struct SherpaOnnxOfflineDolphinModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineZipformerCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineWenetCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineOmnilingualAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineMedAsrCtcModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineFunASRNanoModelConfig {
    encoder_adaptor: *const c_char,
    llm: *const c_char,
    embedding: *const c_char,
    tokenizer: *const c_char,
    system_prompt: *const c_char,
    user_prompt: *const c_char,
    max_new_tokens: i32,
    temperature: c_float,
    top_p: c_float,
    seed: i32,
    language: *const c_char,
    itn: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineQwen3ASRModelConfig {
    conv_frontend: *const c_char,
    encoder: *const c_char,
    decoder: *const c_char,
    tokenizer: *const c_char,
    max_total_len: i32,
    max_new_tokens: i32,
    temperature: c_float,
    top_p: c_float,
    seed: i32,
    hotwords: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineModelConfig {
    transducer: SherpaOnnxOfflineTransducerModelConfig,
    paraformer: SherpaOnnxOfflineParaformerModelConfig,
    nemo_ctc: SherpaOnnxOfflineNemoEncDecCtcModelConfig,
    whisper: SherpaOnnxOfflineWhisperModelConfig,
    tdnn: SherpaOnnxOfflineTdnnModelConfig,
    tokens: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    model_type: *const c_char,
    modeling_unit: *const c_char,
    bpe_vocab: *const c_char,
    telespeech_ctc: *const c_char,
    sense_voice: SherpaOnnxOfflineSenseVoiceModelConfig,
    moonshine: SherpaOnnxOfflineMoonshineModelConfig,
    fire_red_asr: SherpaOnnxOfflineFireRedAsrModelConfig,
    dolphin: SherpaOnnxOfflineDolphinModelConfig,
    zipformer_ctc: SherpaOnnxOfflineZipformerCtcModelConfig,
    canary: SherpaOnnxOfflineCanaryModelConfig,
    wenet_ctc: SherpaOnnxOfflineWenetCtcModelConfig,
    omnilingual: SherpaOnnxOfflineOmnilingualAsrCtcModelConfig,
    medasr: SherpaOnnxOfflineMedAsrCtcModelConfig,
    funasr_nano: SherpaOnnxOfflineFunASRNanoModelConfig,
    fire_red_asr_ctc: SherpaOnnxOfflineFireRedAsrCtcModelConfig,
    qwen3_asr: SherpaOnnxOfflineQwen3ASRModelConfig,
    cohere_transcribe: SherpaOnnxOfflineCohereTranscribeModelConfig,
    w2v_bert_ctc: SherpaOnnxOfflineW2vBertCtcModelConfig,
    kaldi: SherpaOnnxKaldiModelConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineRecognizerConfig {
    feat_config: SherpaOnnxFeatureConfig,
    model_config: SherpaOnnxOfflineModelConfig,
    lm_config: SherpaOnnxOfflineLMConfig,
    decoding_method: *const c_char,
    max_active_paths: i32,
    hotwords_file: *const c_char,
    hotwords_score: c_float,
    rule_fsts: *const c_char,
    rule_fars: *const c_char,
    blank_penalty: c_float,
    hr: SherpaOnnxHomophoneReplacerConfig,
    ctc_fst_decoder_config: SherpaOnnxOfflineCtcFstDecoderConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineRecognizerResult {
    text: *const c_char,
    timestamps: *mut c_float,
    count: i32,
    tokens: *const c_char,
    tokens_arr: *const *const c_char,
    json: *const c_char,
    lang: *const c_char,
    emotion: *const c_char,
    event: *const c_char,
}

#[repr(C)]
struct SherpaOnnxSileroVadModelConfig {
    model: *const c_char,
    threshold: c_float,
    min_silence_duration: c_float,
    min_speech_duration: c_float,
    window_size: i32,
    max_speech_duration: c_float,
}

#[repr(C)]
struct SherpaOnnxTenVadModelConfig {
    model: *const c_char,
    threshold: c_float,
    min_silence_duration: c_float,
    min_speech_duration: c_float,
    window_size: i32,
    max_speech_duration: c_float,
}

#[repr(C)]
struct SherpaOnnxVadModelConfig {
    silero_vad: SherpaOnnxSileroVadModelConfig,
    sample_rate: i32,
    num_threads: i32,
    provider: *const c_char,
    debug: i32,
    ten_vad: SherpaOnnxTenVadModelConfig,
}

#[repr(C)]
struct SherpaOnnxSpeechSegment {
    start: i32,
    samples: *mut c_float,
    n: i32,
}

#[repr(C)]
struct SherpaOnnxSpeakerEmbeddingExtractorConfig {
    model: *const c_char,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineSpeechDenoiserGtcrnModelConfig {
    model: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineSpeechDenoiserDpdfNetModelConfig {
    model: *const c_char,
    attenuation_limit_db: c_float,
}

#[repr(C)]
struct SherpaOnnxOfflineSpeechDenoiserVoxLockModelConfig {
    enroll_model: *const c_char,
    chunk_model: *const c_char,
    voice_sample: *const c_char,
}

#[repr(C)]
struct SherpaOnnxOfflineSpeechDenoiserModelConfig {
    gtcrn: SherpaOnnxOfflineSpeechDenoiserGtcrnModelConfig,
    num_threads: i32,
    debug: i32,
    provider: *const c_char,
    dpdfnet: SherpaOnnxOfflineSpeechDenoiserDpdfNetModelConfig,
    voxlock: SherpaOnnxOfflineSpeechDenoiserVoxLockModelConfig,
}

#[repr(C)]
struct SherpaOnnxOfflineSpeechDenoiserConfig {
    model: SherpaOnnxOfflineSpeechDenoiserModelConfig,
}

#[repr(C)]
struct SherpaOnnxDenoisedAudio {
    samples: *const c_float,
    n: i32,
    sample_rate: i32,
}

#[link(name = "sherpa-onnx-c-api")]
extern "C" {
    fn SherpaOnnxCreateOfflineRecognizer(
        config: *const SherpaOnnxOfflineRecognizerConfig,
    ) -> *const c_void;
    fn SherpaOnnxDestroyOfflineRecognizer(recognizer: *const c_void);
    fn SherpaOnnxCreateOfflineStream(recognizer: *const c_void) -> *const c_void;
    fn SherpaOnnxDestroyOfflineStream(stream: *const c_void);
    fn SherpaOnnxAcceptWaveformOffline(
        stream: *const c_void,
        sample_rate: i32,
        samples: *const c_float,
        n: i32,
    );
    fn SherpaOnnxDecodeOfflineStream(recognizer: *const c_void, stream: *const c_void);
    fn SherpaOnnxGetOfflineStreamResult(
        stream: *const c_void,
    ) -> *const SherpaOnnxOfflineRecognizerResult;
    fn SherpaOnnxDestroyOfflineRecognizerResult(r: *const SherpaOnnxOfflineRecognizerResult);

    fn SherpaOnnxCreateVoiceActivityDetector(
        config: *const SherpaOnnxVadModelConfig,
        buffer_size_in_seconds: c_float,
    ) -> *const c_void;
    fn SherpaOnnxDestroyVoiceActivityDetector(p: *const c_void);
    fn SherpaOnnxVoiceActivityDetectorAcceptWaveform(
        p: *const c_void,
        samples: *const c_float,
        n: i32,
    );
    fn SherpaOnnxVoiceActivityDetectorEmpty(p: *const c_void) -> i32;
    fn SherpaOnnxVoiceActivityDetectorDetected(p: *const c_void) -> i32;
    fn SherpaOnnxVoiceActivityDetectorPop(p: *const c_void);
    fn SherpaOnnxVoiceActivityDetectorFront(p: *const c_void) -> *const SherpaOnnxSpeechSegment;
    fn SherpaOnnxDestroySpeechSegment(p: *const SherpaOnnxSpeechSegment);

    fn SherpaOnnxCreateSpeakerEmbeddingExtractor(
        config: *const SherpaOnnxSpeakerEmbeddingExtractorConfig,
    ) -> *const c_void;
    fn SherpaOnnxDestroySpeakerEmbeddingExtractor(p: *const c_void);
    fn SherpaOnnxSpeakerEmbeddingExtractorDim(p: *const c_void) -> i32;
    fn SherpaOnnxSpeakerEmbeddingExtractorCreateStream(p: *const c_void) -> *const c_void;
    fn SherpaOnnxOnlineStreamAcceptWaveform(
        stream: *const c_void,
        sample_rate: i32,
        samples: *const c_float,
        n: i32,
    );
    fn SherpaOnnxOnlineStreamInputFinished(stream: *const c_void);
    fn SherpaOnnxDestroyOnlineStream(stream: *const c_void);
    fn SherpaOnnxSpeakerEmbeddingExtractorIsReady(
        p: *const c_void,
        stream: *const c_void,
    ) -> i32;
    fn SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(
        p: *const c_void,
        stream: *const c_void,
    ) -> *const c_float;
    fn SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(v: *const c_float);

    fn SherpaOnnxCreateOfflineSpeechDenoiser(
        config: *const SherpaOnnxOfflineSpeechDenoiserConfig,
    ) -> *const c_void;
    fn SherpaOnnxDestroyOfflineSpeechDenoiser(sd: *const c_void);
    fn SherpaOnnxOfflineSpeechDenoiserRun(
        sd: *const c_void,
        samples: *const c_float,
        n: i32,
        sample_rate: i32,
    ) -> *const SherpaOnnxDenoisedAudio;
    fn SherpaOnnxDestroyDenoisedAudio(p: *const SherpaOnnxDenoisedAudio);
}

fn to_cstring(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new("").unwrap())
}

// ============================================================================
// Safe Rust Wrappers
// ============================================================================

pub struct WhisperRecognizer {
    ptr: *const c_void,
}

unsafe impl Send for WhisperRecognizer {}
unsafe impl Sync for WhisperRecognizer {}

impl WhisperRecognizer {
    pub fn new(
        encoder: &str,
        decoder: &str,
        tokens: &str,
        language: &str,
        provider: &str,
        num_threads: i32,
        tail_paddings: i32,
        feature_dim: i32,
    ) -> Result<Self> {
        let c_enc = to_cstring(encoder);
        let c_dec = to_cstring(decoder);
        let c_tok = to_cstring(tokens);
        let c_lang = to_cstring(language);
        let c_task = to_cstring("transcribe");
        let c_prov = to_cstring(provider);
        let c_method = to_cstring("greedy_search");

        let mut cfg: SherpaOnnxOfflineRecognizerConfig = unsafe { mem::zeroed() };
        cfg.feat_config.sample_rate = 16000;
        cfg.feat_config.feature_dim = feature_dim;
        cfg.model_config.whisper.encoder = c_enc.as_ptr();
        cfg.model_config.whisper.decoder = c_dec.as_ptr();
        cfg.model_config.whisper.language = c_lang.as_ptr();
        cfg.model_config.whisper.task = c_task.as_ptr();
        cfg.model_config.whisper.tail_paddings = tail_paddings;
        cfg.model_config.tokens = c_tok.as_ptr();
        cfg.model_config.num_threads = num_threads;
        cfg.model_config.debug = 0;
        cfg.model_config.provider = c_prov.as_ptr();
        cfg.decoding_method = c_method.as_ptr();

        let ptr = unsafe { SherpaOnnxCreateOfflineRecognizer(&cfg) };
        if ptr.is_null() {
            return Err(anyhow!(
                "SherpaOnnxCreateOfflineRecognizer returned null (provider={provider})"
            ));
        }
        Ok(Self { ptr })
    }

    pub fn transcribe(&mut self, sample_rate: i32, samples: &[f32]) -> String {
        unsafe {
            let stream = SherpaOnnxCreateOfflineStream(self.ptr);
            if stream.is_null() {
                return String::new();
            }
            SherpaOnnxAcceptWaveformOffline(
                stream,
                sample_rate,
                samples.as_ptr(),
                samples.len() as i32,
            );
            SherpaOnnxDecodeOfflineStream(self.ptr, stream);
            let res_ptr = SherpaOnnxGetOfflineStreamResult(stream);
            let text = if !res_ptr.is_null() && !(*res_ptr).text.is_null() {
                CStr::from_ptr((*res_ptr).text)
                    .to_string_lossy()
                    .trim()
                    .to_string()
            } else {
                String::new()
            };
            if !res_ptr.is_null() {
                SherpaOnnxDestroyOfflineRecognizerResult(res_ptr);
            }
            SherpaOnnxDestroyOfflineStream(stream);
            text
        }
    }
}

impl Drop for WhisperRecognizer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { SherpaOnnxDestroyOfflineRecognizer(self.ptr) };
        }
    }
}

pub struct VadSpeechSegment {
    pub samples: Vec<f32>,
}

pub struct SileroVad {
    ptr: *const c_void,
    window_size: usize,
    pub kind: &'static str,
}

unsafe impl Send for SileroVad {}
unsafe impl Sync for SileroVad {}

impl SileroVad {
    pub fn new(
        model: &str,
        threshold: f32,
        min_silence_duration: f32,
        min_speech_duration: f32,
        max_speech_duration: f32,
        buffer_seconds: f32,
    ) -> Result<Self> {
        let c_model = to_cstring(model);
        let c_prov = to_cstring("cpu");

        let mut cfg: SherpaOnnxVadModelConfig = unsafe { mem::zeroed() };
        cfg.silero_vad.model = c_model.as_ptr();
        cfg.silero_vad.threshold = threshold;
        cfg.silero_vad.min_silence_duration = min_silence_duration;
        cfg.silero_vad.min_speech_duration = min_speech_duration;
        cfg.silero_vad.window_size = 512;
        cfg.silero_vad.max_speech_duration = max_speech_duration;
        cfg.sample_rate = 16000;
        cfg.num_threads = 1;
        cfg.provider = c_prov.as_ptr();
        cfg.debug = 0;

        let ptr = unsafe { SherpaOnnxCreateVoiceActivityDetector(&cfg, buffer_seconds) };
        if ptr.is_null() {
            return Err(anyhow!("SherpaOnnxCreateVoiceActivityDetector returned null"));
        }
        Ok(Self {
            ptr,
            window_size: 512,
            kind: "silero-vad",
        })
    }

    pub fn new_ten_vad(
        model: &str,
        threshold: f32,
        min_silence_duration: f32,
        min_speech_duration: f32,
        max_speech_duration: f32,
        buffer_seconds: f32,
    ) -> Result<Self> {
        let c_model = to_cstring(model);
        let c_prov = to_cstring("cpu");

        let mut cfg: SherpaOnnxVadModelConfig = unsafe { mem::zeroed() };
        cfg.ten_vad.model = c_model.as_ptr();
        cfg.ten_vad.threshold = threshold;
        cfg.ten_vad.min_silence_duration = min_silence_duration;
        cfg.ten_vad.min_speech_duration = min_speech_duration;
        cfg.ten_vad.window_size = 256; // 16ms frames for ultra-fast speech boundary detection
        cfg.ten_vad.max_speech_duration = max_speech_duration;
        cfg.sample_rate = 16000;
        cfg.num_threads = 1;
        cfg.provider = c_prov.as_ptr();
        cfg.debug = 0;

        let ptr = unsafe { SherpaOnnxCreateVoiceActivityDetector(&cfg, buffer_seconds) };
        if ptr.is_null() {
            return Err(anyhow!(
                "SherpaOnnxCreateVoiceActivityDetector (TEN-VAD) returned null"
            ));
        }
        Ok(Self {
            ptr,
            window_size: 256,
            kind: "ten-vad",
        })
    }

    pub fn window_size(&self) -> usize {
        self.window_size
    }

    pub fn accept_waveform(&mut self, samples: &[f32]) {
        unsafe {
            SherpaOnnxVoiceActivityDetectorAcceptWaveform(
                self.ptr,
                samples.as_ptr(),
                samples.len() as i32,
            );
        }
    }

    pub fn is_speech(&self) -> bool {
        unsafe { SherpaOnnxVoiceActivityDetectorDetected(self.ptr) == 1 }
    }

    pub fn is_empty(&self) -> bool {
        unsafe { SherpaOnnxVoiceActivityDetectorEmpty(self.ptr) == 1 }
    }

    pub fn front(&self) -> VadSpeechSegment {
        unsafe {
            let seg = SherpaOnnxVoiceActivityDetectorFront(self.ptr);
            if seg.is_null() || (*seg).samples.is_null() || (*seg).n <= 0 {
                if !seg.is_null() {
                    SherpaOnnxDestroySpeechSegment(seg);
                }
                return VadSpeechSegment {
                    samples: Vec::new(),
                };
            }
            let slice = std::slice::from_raw_parts((*seg).samples, (*seg).n as usize);
            let samples = slice.to_vec();
            SherpaOnnxDestroySpeechSegment(seg);
            VadSpeechSegment { samples }
        }
    }

    pub fn pop(&mut self) {
        unsafe { SherpaOnnxVoiceActivityDetectorPop(self.ptr) };
    }
}

impl Drop for SileroVad {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { SherpaOnnxDestroyVoiceActivityDetector(self.ptr) };
        }
    }
}

pub struct EmbeddingExtractor {
    ptr: *const c_void,
    dim: usize,
}

unsafe impl Send for EmbeddingExtractor {}
unsafe impl Sync for EmbeddingExtractor {}

impl EmbeddingExtractor {
    pub fn new(model: &str, num_threads: i32) -> Result<Self> {
        let c_model = to_cstring(model);
        let c_prov = to_cstring("cpu");
        let cfg = SherpaOnnxSpeakerEmbeddingExtractorConfig {
            model: c_model.as_ptr(),
            num_threads,
            debug: 0,
            provider: c_prov.as_ptr(),
        };
        let ptr = unsafe { SherpaOnnxCreateSpeakerEmbeddingExtractor(&cfg) };
        if ptr.is_null() {
            return Err(anyhow!(
                "SherpaOnnxCreateSpeakerEmbeddingExtractor returned null"
            ));
        }
        let dim = unsafe { SherpaOnnxSpeakerEmbeddingExtractorDim(ptr) }.max(0) as usize;
        Ok(Self { ptr, dim })
    }

    pub fn compute(&mut self, samples: &[f32], sample_rate: i32) -> Option<Vec<f32>> {
        if self.dim == 0 || samples.len() < 4000 {
            return None;
        }
        unsafe {
            let stream = SherpaOnnxSpeakerEmbeddingExtractorCreateStream(self.ptr);
            if stream.is_null() {
                return None;
            }
            SherpaOnnxOnlineStreamAcceptWaveform(
                stream,
                sample_rate,
                samples.as_ptr(),
                samples.len() as i32,
            );
            SherpaOnnxOnlineStreamInputFinished(stream);
            let ready = SherpaOnnxSpeakerEmbeddingExtractorIsReady(self.ptr, stream);
            let result = if ready != 0 {
                let emb_ptr =
                    SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(self.ptr, stream);
                if emb_ptr != ptr::null() {
                    let vec = std::slice::from_raw_parts(emb_ptr, self.dim).to_vec();
                    SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(emb_ptr);
                    Some(vec)
                } else {
                    None
                }
            } else {
                None
            };
            SherpaOnnxDestroyOnlineStream(stream);
            result
        }
    }
}

impl Drop for EmbeddingExtractor {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { SherpaOnnxDestroySpeakerEmbeddingExtractor(self.ptr) };
        }
    }
}

pub struct GtcrnDenoiser {
    ptr: *const c_void,
}

unsafe impl Send for GtcrnDenoiser {}
unsafe impl Sync for GtcrnDenoiser {}

impl GtcrnDenoiser {
    pub fn new(model: &str, num_threads: i32) -> Result<Self> {
        let c_model = to_cstring(model);
        let c_prov = to_cstring("cpu");
        let mut cfg: SherpaOnnxOfflineSpeechDenoiserConfig = unsafe { mem::zeroed() };
        cfg.model.gtcrn.model = c_model.as_ptr();
        cfg.model.num_threads = num_threads;
        cfg.model.debug = 0;
        cfg.model.provider = c_prov.as_ptr();

        let ptr = unsafe { SherpaOnnxCreateOfflineSpeechDenoiser(&cfg) };
        if ptr.is_null() {
            return Err(anyhow!("SherpaOnnxCreateOfflineSpeechDenoiser returned null"));
        }
        Ok(Self { ptr })
    }

    pub fn denoise(&mut self, samples_16k: &[f32]) -> Vec<f32> {
        if samples_16k.len() < 512 {
            return samples_16k.to_vec();
        }
        unsafe {
            let res = SherpaOnnxOfflineSpeechDenoiserRun(
                self.ptr,
                samples_16k.as_ptr(),
                samples_16k.len() as i32,
                16000,
            );
            if res.is_null() || (*res).samples.is_null() || (*res).n <= 0 {
                if !res.is_null() {
                    SherpaOnnxDestroyDenoisedAudio(res);
                }
                return samples_16k.to_vec();
            }
            let out = std::slice::from_raw_parts((*res).samples, (*res).n as usize).to_vec();
            SherpaOnnxDestroyDenoisedAudio(res);
            out
        }
    }
}

impl Drop for GtcrnDenoiser {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { SherpaOnnxDestroyOfflineSpeechDenoiser(self.ptr) };
        }
    }
}
