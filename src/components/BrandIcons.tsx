import {
  Activity,
  AudioLines,
  Box,
  Code2,
  Compass,
  Cpu,
  Flame,
  Infinity as InfinityIcon,
  Layers,
  MessageSquareMore,
  Network,
  Sparkles,
  Terminal,
  Waves,
  Zap,
} from 'lucide-react';
import type { AccountKind } from '../types';

export function OpenAiGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M21.2 10.1a5.3 5.3 0 0 0-.46-4.35 5.36 5.36 0 0 0-5.76-2.58A5.36 5.36 0 0 0 5.83 5.09a5.37 5.37 0 0 0-3.59 2.6 5.36 5.36 0 0 0 .66 6.28 5.3 5.3 0 0 0 .46 4.35 5.36 5.36 0 0 0 5.76 2.58 5.36 5.36 0 0 0 9.15-1.92 5.37 5.37 0 0 0 3.59-2.6 5.36 5.36 0 0 0-.66-6.28ZM13.26 20.6a3.96 3.96 0 0 1-2.54-.92l.13-.07 4.22-2.44a.68.68 0 0 0 .34-.59v-5.95l1.78 1.03a.06.06 0 0 1 .03.05v4.93a3.98 3.98 0 0 1-3.96 3.96Zm-8.54-3.65a3.95 3.95 0 0 1-.47-2.66l.13.08 4.22 2.43a.68.68 0 0 0 .69 0l5.15-2.97v2.06a.06.06 0 0 1-.03.06l-4.26 2.46a3.98 3.98 0 0 1-5.43-1.46ZM3.6 7.7a3.95 3.95 0 0 1 2.07-1.74v5.02a.68.68 0 0 0 .34.59l5.15 2.97-1.78 1.03a.06.06 0 0 1-.06 0L5.06 13.1A3.98 3.98 0 0 1 3.6 7.7Zm14.65 3.4-5.15-2.97 1.78-1.03a.06.06 0 0 1 .06 0l4.26 2.46a3.98 3.98 0 0 1-.61 7.18v-5.05a.68.68 0 0 0-.34-.59Zm1.77-2.67-.13-.08-4.22-2.44a.68.68 0 0 0-.69 0l-5.15 2.97V6.82a.06.06 0 0 1 .03-.06l4.26-2.46a3.98 3.98 0 0 1 5.9 4.13Zm-11.15 3.66-1.78-1.03a.06.06 0 0 1-.03-.05V6.08a3.98 3.98 0 0 1 6.53-3.05l-.13.07-4.22 2.44a.68.68 0 0 0-.34.59l-.03 5.96Zm.97-2.09 2.29-1.32 2.29 1.32v2.65l-2.29 1.32-2.29-1.32V10Z"
        fill="currentColor"
      />
    </svg>
  );
}

export function GeminiGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 2c.2 5.38 4.62 9.8 10 10-5.38.2-9.8 4.62-10 10-.2-5.38-4.62-9.8-10-10 5.38-.2 9.8-4.62 10-10Z"
        fill="currentColor"
      />
    </svg>
  );
}

export function ClaudeGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 2v20M4.93 4.93l14.14 14.14M2 12h20M4.93 19.07 19.07 4.93"
        stroke="currentColor"
        strokeWidth="2.3"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function GrokGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M5 19 19 5M9.5 6.5A6.5 6.5 0 0 1 18.5 14M14.5 17.5A6.5 6.5 0 0 1 5.5 10"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function DeepSeekGlyph({ size = 14 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M4 13.5C4 9.5 7.5 6.5 12 6.5c3.2 0 5.7 1.6 7.5 4.2.5.7.9 1.6.5 2.5-.6 1.5-2.6 2.8-5.5 3.3-1.4.2-2.9.9-4.1 1.7-.7.5-1.6.2-1.9-.6-.4-1.2-1.2-1.8-2.3-2.2C4.9 15 4 14.4 4 13.5Z"
        stroke="currentColor"
        strokeWidth="1.9"
        strokeLinejoin="round"
      />
      <circle cx="14.5" cy="11" r="1.2" fill="currentColor" />
    </svg>
  );
}

export function ProviderGlyph({ kind, size = 14 }: { kind: AccountKind; size?: number }) {
  switch (kind) {
    case 'open_ai':
      return <OpenAiGlyph size={size} />;
    case 'google':
      return <GeminiGlyph size={size} />;
    case 'claude':
      return <ClaudeGlyph size={size} />;
    case 'grok':
      return <GrokGlyph size={size} />;
    case 'copilot':
      return <Code2 size={size} strokeWidth={2.1} />;
    case 'cursor':
      return <Box size={size} strokeWidth={2.1} />;
    case 'zhipu':
      return <Layers size={size} strokeWidth={2.1} />;
    case 'mini_max':
      return <Waves size={size} strokeWidth={2.1} />;
    case 'deep_seek':
      return <DeepSeekGlyph size={size} />;
    case 'open_router':
      return <Sparkles size={size} strokeWidth={2.1} />;
    case 'silicon_flow':
      return <Zap size={size} strokeWidth={2.1} />;
    case 'one_api':
      return <Network size={size} strokeWidth={2.1} />;
    case 'open_ai_api':
      return <OpenAiGlyph size={size} />;
    case 'anthropic_api':
      return <ClaudeGlyph size={size} />;
    case 'mistral':
      return <Flame size={size} strokeWidth={2.1} />;
    case 'perplexity':
      return <Compass size={size} strokeWidth={2.1} />;
    case 'together':
      return <Activity size={size} strokeWidth={2.1} />;
    case 'muse':
      return <InfinityIcon size={size} strokeWidth={2.2} />;
    case 'manus':
      return <Sparkles size={size} strokeWidth={2.1} />;
    case 'poe':
      return <MessageSquareMore size={size} strokeWidth={2.1} />;
    case 'xai_api':
      return <Terminal size={size} strokeWidth={2.1} />;
    case 'eleven_labs':
      return <AudioLines size={size} strokeWidth={2.2} />;
    case 'moonshot':
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5Z" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
        </svg>
      );
    case 'custom':
    default:
      return <Cpu size={size} strokeWidth={2.1} />;
  }
}
