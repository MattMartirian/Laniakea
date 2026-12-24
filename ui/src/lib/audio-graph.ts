/**
 * The Web Audio graph of the song or video on screen. A media element can be handed to Web Audio only once, so
 * everything that wants to listen or change the sound (the live views, the equalizer) shares this one graph:
 *
 *   element -> filters (the equalizer) -> limiter -> analyser -> volume -> speakers
 *
 * The element stays the player: its speed, pitch correction and position work as before. Its volume does not:
 * once an element is in a graph the browser stops applying `volume` to what the graph receives (tested), so the
 * graph's own volume node follows `volume` and `muted`. The analyser sits before it, so the drawings do not
 * shrink when the volume goes down. The page and
 * the files are the same origin, so the element's data is not tainted and the graph needs no CORS or CSP change.
 */
import { settings } from './state/settings.svelte';

/** One band of the equalizer, as the audio nodes take it. */
export interface FilterSpec {
  type: BiquadFilterType;
  /** Centre or corner frequency in Hz. */
  freq: number;
  /** Gain in dB (peaking and shelves). */
  gain: number;
  /** Width: the Q of a peak, or the resonance of a shelf. */
  q: number;
}

export interface Graph {
  context: AudioContext;
  analyser: AnalyserNode;
  /** The filters in the chain now, in order. */
  filters: BiquadFilterNode[];
  limiter: DynamicsCompressorNode;
  /** The master volume, kept equal to the element's `volume` and `muted`. */
  volume: GainNode;
  /** Replaces the equalizer chain: nodes are reused and eased to their new values when the count is the same. */
  setFilters(specs: readonly FilterSpec[]): void;
  /** Turns the limiter on, or off so a boost can go past full scale and distort. */
  limit(on: boolean): void;
}

const graphs = new WeakMap<HTMLMediaElement, Graph>();

/**
 * Lets go of the graph of `element`: the context is closed so the browser frees its audio thread and buffers
 * once the element is gone, instead of keeping one running context for every song that was opened.
 */
export function releaseGraph(element: HTMLMediaElement): void {
  const graph = graphs.get(element);
  if (!graph) return;
  graphs.delete(element);
  void graph.context.close().catch(() => undefined);
}

/** The graph of `element` if one was already built, without building it. */
export function existingGraph(element: HTMLMediaElement): Graph | undefined {
  return graphs.get(element);
}

/** The graph of `element`, built on first use. Undefined when the browser cannot build one. */
export function graphOf(element: HTMLMediaElement): Graph | undefined {
  const found = graphs.get(element);
  if (found) return found;
  try {
    const context = new AudioContext();
    const source = context.createMediaElementSource(element);
    const analyser = context.createAnalyser();
    analyser.fftSize = 8192;
    analyser.smoothingTimeConstant = 0.6;
    analyser.minDecibels = -100;
    analyser.maxDecibels = -6;
    // Catches a boost that would clip. It does nothing while the signal stays under the threshold.
    const limiter = context.createDynamicsCompressor();
    limiter.threshold.value = -2;
    limiter.knee.value = 0;
    limiter.ratio.value = 20;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.12;
    limiter.connect(analyser);
    const volume = context.createGain();
    const follow = () => {
      volume.gain.value = element.muted ? 0 : element.volume;
    };
    follow();
    element.addEventListener('volumechange', follow);
    analyser.connect(volume);
    volume.connect(context.destination);

    const graph: Graph = {
      context,
      analyser,
      limiter,
      volume,
      filters: [],
      limit(on) {
        // A ratio of 1 with the threshold at full scale leaves the signal untouched.
        limiter.threshold.value = on ? -2 : 0;
        limiter.ratio.value = on ? 20 : 1;
      },
      setFilters(specs) {
        const same = specs.length === graph.filters.length;
        if (!same) {
          source.disconnect();
          graph.filters.forEach((f) => f.disconnect());
          graph.filters = specs.map(() => context.createBiquadFilter());
          let previous: AudioNode = source;
          for (const filter of graph.filters) {
            previous.connect(filter);
            previous = filter;
          }
          previous.connect(limiter);
        }
        const now = context.currentTime;
        specs.forEach((spec, i) => {
          const filter = graph.filters[i];
          if (!filter) return;
          filter.type = spec.type;
          // A short ease keeps a dragged slider from clicking.
          filter.frequency.setTargetAtTime(spec.freq, now, 0.015);
          filter.gain.setTargetAtTime(spec.gain, now, 0.015);
          filter.Q.setTargetAtTime(spec.q, now, 0.015);
        });
      },
    };
    graph.limit(!settings.eqUnlimited);
    source.connect(limiter);
    // A suspended context is silent, and once the element is in the graph it needs the context to be heard.
    const wake = () => void context.resume().catch(() => undefined);
    element.addEventListener('play', wake);
    wake();
    graphs.set(element, graph);
    return graph;
  } catch {
    return undefined;
  }
}
