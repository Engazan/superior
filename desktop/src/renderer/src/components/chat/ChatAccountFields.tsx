import { useEffect, useState } from 'react'
import { builtinIcon } from '@shared/icons'
import { chatProviderName, type ChatProvider } from '@shared/native-chat'
import type { CustomMemoryPreset } from '@shared/types'
import { useI18n } from '../../i18n'
import { PresetIcon } from '../PresetIcon'
import { ChoiceCards, Notice, Select } from '../ui'

export function useChatAccounts(enabled = true) {
  const [accounts, setAccounts] = useState<CustomMemoryPreset[]>([])
  const [loaded, setLoaded] = useState(false)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    if (!enabled) return
    let active = true
    void window.api.listCustomMemoryPresets().then(items => {
      if (active) setAccounts(items.filter(item => item.location !== 'wsl'))
    }).catch(() => {
      if (active) setFailed(true)
    }).finally(() => {
      if (active) setLoaded(true)
    })
    return () => { active = false }
  }, [enabled])
  return { accounts, loaded, failed }
}

function providerIcon(provider: ChatProvider): React.JSX.Element {
  return <PresetIcon iconType="image" icon={builtinIcon(provider)?.dataUrl}
    className={`size-5 ${provider === 'codex' ? 'superior-usage-codex-icon' : ''}`} />
}

export function ChatProviderPicker({ value, onChange }: { value: ChatProvider; onChange: (provider: ChatProvider) => void }): React.JSX.Element {
  const { t } = useI18n()
  const providers: ChatProvider[] = ['codex', 'claude']
  return <ChoiceCards value={value} onChange={onChange} aria-label={t('chat.provider')}
    options={providers.map(provider => ({ value: provider, label: chatProviderName(provider), icon: providerIcon(provider) }))} />
}

export function ChatAccountSelect({ provider, value, onChange, accounts, loaded, failed, disabled }: {
  provider: ChatProvider
  value: string
  onChange: (accountId: string) => void
  accounts: CustomMemoryPreset[]
  loaded: boolean
  failed: boolean
  disabled: boolean
}): React.JSX.Element {
  const { t } = useI18n()
  return <div className="space-y-2">
    <label className="block space-y-1 text-xs text-fgmuted"><span>{t('chat.account')}</span>
      <Select className="w-full" value={value} disabled={disabled || !loaded} onChange={event => onChange(event.target.value)}>
        <option value="">{t('chat.defaultAccount')}</option>
        {accounts.filter(account => account.provider === provider).map(account => <option key={account.id} value={account.id}>
          {account.name} · {account.displayPath}
        </option>)}
      </Select>
    </label>
    {failed && <Notice>{t('chat.accountLoadFailed')}</Notice>}
  </div>
}
