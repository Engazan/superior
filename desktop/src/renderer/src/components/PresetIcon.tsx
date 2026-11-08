import { builtinIcon } from '@shared/icons'
import type { PresetIconType } from '../types'

// The Codex mark is solid black; invert it on dark chrome so it stays visible.
const CODEX_ICON = builtinIcon('codex')?.dataUrl

interface Props {
  iconType?: PresetIconType
  icon?: string
  className?: string
}

/**
 * Renders a preset's icon — an emoji/character or a custom image. Always
 * decorative (the preset name sits next to it), so it's hidden from AT.
 */
export function PresetIcon({ iconType, icon, className }: Props): React.JSX.Element {
  if (iconType === 'image' && icon) {
    const tone = icon === CODEX_ICON ? 'superior-usage-codex-icon ' : ''
    return <img src={icon} alt="" className={`${tone}object-contain ${className ?? 'h-4 w-4'}`} />
  }
  return (
    <span aria-hidden className={`inline-flex items-center justify-center leading-none ${className ?? ''}`}>
      {icon || '▰'}
    </span>
  )
}
