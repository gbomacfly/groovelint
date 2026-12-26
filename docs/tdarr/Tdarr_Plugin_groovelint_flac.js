/* eslint-disable */
// For the library in Tdarr that converts music for groovelint, see "Tdarr" in the guide.
// Put it into Plugins/Local of the Tdarr server.
const details = () => ({
  id: 'Tdarr_Plugin_groovelint_flac',
  Stage: 'Pre-processing',
  Name: 'groovelint: music without loss to FLAC',
  Type: 'Audio',
  Operation: 'Transcode',
  Description: 'Converts WAV, AIFF, Monkey\'s Audio and WavPack to FLAC. The sound stays exactly the same, '
    + 'tags and covers come along as far as FFmpeg can read them. groovelint restores the rest.',
  Version: '1.0.0',
  Tags: 'pre-processing,ffmpeg,audio only',
  Inputs: [],
});

const LOSSLESS = ['wav', 'aiff', 'aif', 'ape', 'wv'];

const plugin = (file, librarySettings, inputs, otherArguments) => {
  const response = {
    processFile: false,
    preset: '',
    container: '.flac',
    handbrakeMode: false,
    ffmpegMode: true,
    reQueueAfter: false,
    infoLog: '',
  };
  const container = String(file.container || '').toLowerCase();
  if (!LOSSLESS.includes(container)) {
    response.infoLog += `☑ ${container} is not converted\n`;
    return response;
  }
  const streams = (file.ffProbeData && file.ffProbeData.streams) || [];
  const audio = streams.find((s) => s.codec_type === 'audio');
  if (!audio) {
    response.infoLog += '☒ there is no sound in it\n';
    return response;
  }
  // FLAC has whole numbers only, so these would lose something
  const codec = String(audio.codec_name || '');
  if (/^pcm_(f|s32|s64)/.test(codec) || /^(fltp?|dblp?)$/.test(String(audio.sample_fmt || ''))) {
    response.infoLog += `☒ ${codec} does not fit into FLAC without loss\n`;
    return response;
  }
  response.preset = ',-map 0:a:0 -map 0:v? -map_metadata 0 -c:v copy -disposition:v attached_pic '
    + '-c:a flac -compression_level 8';
  response.processFile = true;
  response.infoLog += `☒ ${container} becomes FLAC\n`;
  return response;
};

module.exports.details = details;
module.exports.plugin = plugin;
