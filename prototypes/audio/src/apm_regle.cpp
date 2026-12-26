// L'APM de WebRTC avec les réglages d'AEC3 que le SDK LiveKit ne laisse pas changer.
// Même bibliothèque que le SDK, déjà liée : seul ce fichier s'ajoute.
#include <cstdint>
#include <optional>

#include "api/audio/audio_processing.h"
#include "api/audio/builtin_audio_processing_builder.h"
#include "api/audio/echo_canceller3_config.h"
#include "api/environment/environment_factory.h"

extern "C" {

// Même ordre et mêmes types que `ReglageAec` dans apm.rs.
struct OndcordReglageAec {
  int32_t cadence_interne;
  int32_t niveau_bruit;  // -1 : aucune réduction, 0 à 3 : de légère à très forte
  int32_t gain_automatique;
  int32_t anti_echo;
  int32_t filtre_blocs;  // 4 ms par bloc
  float erle_max_grave;
  float erle_max_aigu;
  float voix_transparent_grave;
  float voix_supprime_grave;
  float voix_transparent_aigu;
  float voix_supprime_aigu;
  float detection_echo;   // écho sur voix sous lequel la voix locale est déclarée dominante
  float detection_sortie;
  float detection_bruit;
  int32_t detection_blocs;
  int32_t maintien_blocs;
  float reverberation;
};

struct OndcordApm {
  webrtc::scoped_refptr<webrtc::AudioProcessing> apm;
};

static webrtc::EchoCanceller3Config Regler(webrtc::EchoCanceller3Config c,
                                           const OndcordReglageAec& r) {
  c.filter.refined.length_blocks = r.filtre_blocs;
  c.filter.coarse.length_blocks = r.filtre_blocs;
  c.erle.max_l = r.erle_max_grave;
  c.erle.max_h = r.erle_max_aigu;
  auto& s = c.suppressor;
  s.nearend_tuning.mask_lf.enr_transparent = r.voix_transparent_grave;
  s.nearend_tuning.mask_lf.enr_suppress = r.voix_supprime_grave;
  s.nearend_tuning.mask_hf.enr_transparent = r.voix_transparent_aigu;
  s.nearend_tuning.mask_hf.enr_suppress = r.voix_supprime_aigu;
  s.dominant_nearend_detection.enr_threshold = r.detection_echo;
  s.dominant_nearend_detection.enr_exit_threshold = r.detection_sortie;
  s.dominant_nearend_detection.snr_threshold = r.detection_bruit;
  s.dominant_nearend_detection.trigger_threshold = r.detection_blocs;
  s.dominant_nearend_detection.hold_duration = r.maintien_blocs;
  c.ep_strength.default_len = r.reverberation;
  c.ep_strength.nearend_len = r.reverberation;
  return c;
}

// Rend nul si AEC3 juge un réglage hors limites.
OndcordApm* ondcord_apm_creer(const OndcordReglageAec* r) {
  webrtc::AudioProcessing::Config config;
  config.pipeline.maximum_internal_processing_rate = r->cadence_interne;
  config.echo_canceller.enabled = r->anti_echo != 0;
  config.high_pass_filter.enabled = true;
  config.noise_suppression.enabled = r->niveau_bruit >= 0;
  if (r->niveau_bruit >= 0) {
    config.noise_suppression.level =
        static_cast<webrtc::AudioProcessing::Config::NoiseSuppression::Level>(r->niveau_bruit);
  }
  config.gain_controller2.enabled = r->gain_automatique != 0;
  config.gain_controller2.adaptive_digital.enabled = r->gain_automatique != 0;

  auto mono = Regler(webrtc::EchoCanceller3Config(), *r);
  auto stereo = Regler(webrtc::EchoCanceller3Config::CreateDefaultMultichannelConfig(), *r);
  if (!webrtc::EchoCanceller3Config::Validate(&mono) ||
      !webrtc::EchoCanceller3Config::Validate(&stereo)) {
    return nullptr;
  }
  auto apm = webrtc::BuiltinAudioProcessingBuilder(config)
                 .SetEchoCancellerConfig(mono, stereo)
                 .Build(webrtc::CreateEnvironment());
  return apm ? new OndcordApm{apm} : nullptr;
}

void ondcord_apm_detruire(OndcordApm* a) {
  delete a;
}

int32_t ondcord_apm_micro(OndcordApm* a, int16_t* bloc, int32_t cadence) {
  webrtc::StreamConfig format(cadence, 1);
  return a->apm->ProcessStream(bloc, format, format, bloc);
}

int32_t ondcord_apm_reference(OndcordApm* a, int16_t* bloc, int32_t cadence, int32_t canaux) {
  webrtc::StreamConfig format(cadence, canaux);
  return a->apm->ProcessReverseStream(bloc, format, format, bloc);
}

// Retard mesuré par AEC3 entre la référence et l'écho, en ms, ou -1.
int32_t ondcord_apm_retard(OndcordApm* a) {
  return a->apm->GetStatistics().delay_ms.value_or(-1);
}
}
