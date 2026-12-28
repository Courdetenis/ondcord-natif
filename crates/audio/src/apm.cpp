// L'APM de WebRTC avec les réglages d'AEC3 que le SDK LiveKit ne laisse pas changer.
// Même bibliothèque que le SDK, déjà liée : seul ce fichier s'ajoute.
#include <cstdint>

#include "api/audio/audio_processing.h"
#include "api/audio/builtin_audio_processing_builder.h"
#include "api/audio/echo_canceller3_config.h"
#include "api/environment/environment_factory.h"

using webrtc::AudioProcessing;
using webrtc::EchoCanceller3Config;

struct OndcordApm {
  webrtc::scoped_refptr<AudioProcessing> apm;
};

// Pour des enceintes et un micro studio : la voix locale passe bien mieux quand les deux
// personnes parlent, contre un écho résiduel un peu plus haut. Valeurs mesurées une à une par
// `proto-audio banc --reglages`, en phase 1.
static EchoCanceller3Config Enceintes(EchoCanceller3Config c) {
  // 120 ms de pièce au lieu de 52.
  c.filter.refined.length_blocks = 30;
  c.filter.coarse.length_blocks = 30;
  // Le filtre a le droit d'être bon : 9 dB au lieu de 6. À 16, la voix gagne encore un peu, mais
  // 2 à 6 dB d'écho en plus reviennent.
  c.erle.max_l = 8.0f;
  c.erle.max_h = 4.0f;
  auto& s = c.suppressor;
  // Laisse passer la voix locale trois fois plus près de l'écho.
  s.nearend_tuning.mask_lf.enr_transparent = 3.27f;
  s.nearend_tuning.mask_lf.enr_suppress = 3.3f;
  s.nearend_tuning.mask_hf.enr_transparent = 0.3f;
  s.nearend_tuning.mask_hf.enr_suppress = 0.9f;
  // Les valeurs mono de WebRTC, aussi pour une référence stéréo.
  s.dominant_nearend_detection.enr_threshold = 0.25f;
  s.dominant_nearend_detection.enr_exit_threshold = 10.0f;
  s.dominant_nearend_detection.snr_threshold = 30.0f;
  s.dominant_nearend_detection.trigger_threshold = 12;
  s.dominant_nearend_detection.hold_duration = 50;
  // Une chambre meublée, pas un hall.
  c.ep_strength.default_len = 0.3f;
  c.ep_strength.nearend_len = 0.3f;
  return c;
}

static AudioProcessing::Config Traitement(AudioProcessing::Config config, int32_t bruit) {
  config.noise_suppression.enabled = bruit >= 0;
  if (bruit >= 0) {
    config.noise_suppression.level =
        static_cast<AudioProcessing::Config::NoiseSuppression::Level>(bruit);
  }
  return config;
}

extern "C" {

// `bruit` : -1 sans réduction, 0 à 3 de légère à très forte. Rend nul si AEC3 juge un réglage hors
// limites.
OndcordApm* ondcord_apm_creer(bool enceintes, int32_t bruit) {
  AudioProcessing::Config config;
  config.echo_canceller.enabled = true;
  config.high_pass_filter.enabled = true;
  webrtc::BuiltinAudioProcessingBuilder atelier(Traitement(config, bruit));
  if (enceintes) {
    auto mono = Enceintes(EchoCanceller3Config());
    auto stereo = Enceintes(EchoCanceller3Config::CreateDefaultMultichannelConfig());
    if (!EchoCanceller3Config::Validate(&mono) || !EchoCanceller3Config::Validate(&stereo)) {
      return nullptr;
    }
    atelier.SetEchoCancellerConfig(mono, stereo);
  }
  auto apm = atelier.Build(webrtc::CreateEnvironment());
  return apm ? new OndcordApm{apm} : nullptr;
}

// Seulement le gain automatique, pour une voix déjà nettoyée. Les 50 dB de WebRTC remontent aussi
// le souffle et ce qui reste d'écho : 18 suffisent à un micro discret.
OndcordApm* ondcord_gain_creer() {
  AudioProcessing::Config config;
  config.gain_controller2.enabled = true;
  config.gain_controller2.adaptive_digital.enabled = true;
  config.gain_controller2.adaptive_digital.max_gain_db = 18.0f;
  config.gain_controller2.adaptive_digital.initial_gain_db = 6.0f;
  auto apm = webrtc::BuiltinAudioProcessingBuilder(config).Build(webrtc::CreateEnvironment());
  return apm ? new OndcordApm{apm} : nullptr;
}

void ondcord_apm_detruire(OndcordApm* a) {
  delete a;
}

// Garde ce que l'anti-écho a appris.
void ondcord_apm_regler(OndcordApm* a, int32_t bruit) {
  a->apm->ApplyConfig(Traitement(a->apm->GetConfig(), bruit));
}

int32_t ondcord_apm_micro(OndcordApm* a, int16_t* bloc, int32_t cadence) {
  webrtc::StreamConfig format(cadence, 1);
  return a->apm->ProcessStream(bloc, format, format, bloc);
}

int32_t ondcord_apm_reference(OndcordApm* a, int16_t* bloc, int32_t cadence, int32_t canaux) {
  webrtc::StreamConfig format(cadence, canaux);
  return a->apm->ProcessReverseStream(bloc, format, format, bloc);
}
}
