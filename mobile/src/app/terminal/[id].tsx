import { useDraft } from '../../terminal/useDraft';
import { useRef, useState, type ComponentRef } from 'react';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { Stack, useLocalSearchParams } from 'expo-router';
import { SymbolView } from 'expo-symbols';
import { Alert, Pressable, ScrollView, View } from 'react-native';
import { TerminalView, type TerminalHandle } from '../../terminal/view';
import { client, useApp, useRelay } from '../../ui/provider';
import { Label, useError } from '../../ui/components';
import { amber, Dot, green, Segmented } from '../../ui/kit';
import { ChatView, useTranscript } from '../../terminal/chat';
import { KeyCap, Pill, Tool } from '../../terminal/controls';
import { PromptBox, useKeyboardInset } from '../../terminal/prompt';
import { useAttachments } from '../../terminal/useAttachments';
import { MAX_FONT, MIN_MANUAL_FONT, SMALL_FONT } from '../../terminal/fit';
const keys = [
  ['Esc', '\u001b'],
  ['Tab', '\t'],
  ['^C', '\u0003'],
  ['^D', '\u0004'],
  ['^Z', '\u001a'],
  ['↑', '\u001b[A'],
  ['↓', '\u001b[B'],
  ['←', '\u001b[D'],
  ['→', '\u001b[C'],
  ['⏎', '\r'],
] as const;
export default function Terminal() {
  const insets = useSafeAreaInsets();
  const { id } = useLocalSearchParams<{ id: string }>();
  const { t, colors, selected, preferences, configure } = useApp();
  const state = useRelay();
  const session = state.catalog.sessions.find((s) => s.id === id);
  const fail = useError();
  const terminal = useRef<TerminalHandle>(null);
  const [ready, setReady] = useState(false);
  const [ended, setEnded] = useState(false);
  const { prompt, setPrompt, draftReady } = useDraft(selected?.id ?? '', id, fail);
  const inputLock = useRef(false);
  const root = useRef<ComponentRef<typeof View>>(null);
  const keyboard = useKeyboardInset(root);
  const workspace = state.catalog.workspaces.find(w => w.id === session?.workspaceId);
  const project = state.catalog.projects.find(p => p.path === workspace?.folderPath);
  const [search, setSearch] = useState('');
  const [finding, setFinding] = useState(false);
  const [mode, setMode] = useState<'cli' | 'chat'>('cli');
  const [fitted, setFitted] = useState(13);
  const [ctrl, setCtrl] = useState(false);
  const [busy, setBusy] = useState(false);
  const enabled = ready && !ended && state.connection === 'online';
  const attach = useAttachments(fail);
  /** Raw keys, or (with `prompt`) a prompt the desktop pastes and submits. */
  const input = async (data: string, prompt = false) => {
    if (!enabled || inputLock.current) return false;
    inputLock.current = true;
    setBusy(true);
    try {
      if (prompt) {
        // Images first: the prompt names them.
        const files = attach.items.length ? await attach.upload() : [];
        await client.submit(id, data, files);
        attach.clear();
      }
      else
        await client.input(
          id,
          ctrl && data.length === 1
            ? String.fromCharCode(data.toUpperCase().charCodeAt(0) & 31)
            : data,
        );
      setCtrl(false);
      return true;
    } catch (error) {
      fail(error);
      return false;
    } finally {
      inputLock.current = false;
      setBusy(false);
    }
  };
  const kill = () =>
    Alert.alert(t('kill'), session?.nickname || session?.label, [
      { text: t('cancel'), style: 'cancel' },
      {
        text: t('kill'),
        style: 'destructive',
        onPress: () => {
          void client
            .mutate({ type: 'terminals.kill', sessionId: id, confirmed: true })
            .then(() => client.refresh())
            .catch(fail);
        },
      },
    ]);
  const send = () => {
    if (!enabled || busy || !draftReady || (!prompt && !attach.items.length)) return;
    const raw = ctrl && prompt.length === 1 && !attach.items.length;
    void input(prompt, !raw).then((sent) => {
      if (sent) setPrompt('');
    });
  };
  const font = preferences.terminalFont;
  /** Font −/+ leave Fit and start from the size on screen. */
  const resize = (delta: number) => {
    const from = font === 'fit' ? fitted : font;
    void configure({ terminalFont: Math.min(MAX_FONT, Math.max(MIN_MANUAL_FONT, Math.round(from) + delta)) });
  };
  const connected = state.connection === 'online';
  const chatSupported =
    !!state.capabilities?.actions.includes('transcript.get');
  const chat = mode === 'chat' && chatSupported;
  const transcript = useTranscript(id, chat && connected);
  const quick: [string, string][] = [
    ['1', '1'],
    ['2', '2'],
    ['3', '3'],
    ['↑', '\u001b[A'],
    ['↓', '\u001b[B'],
    ['⏎', '\r'],
    ['Esc', '\u001b'],
  ];
  return (
    <View
      ref={root}
      style={{ flex: 1, backgroundColor: colors.bg, paddingBottom: keyboard.inset }}
    >
      <Stack.Screen
        options={{
          title: session?.nickname || session?.label || 'Terminal',
          headerRight: () => (
            <Pressable
              accessibilityRole="button"
              accessibilityLabel={t('kill')}
              disabled={!enabled || !state.capabilities}
              onPress={kill}
              hitSlop={10}
              style={{ opacity: !enabled || !state.capabilities ? 0.35 : 1 }}
            >
              <SymbolView
                name={{ ios: 'xmark.octagon', android: 'cancel' }}
                size={22}
                tintColor={colors.danger}
                fallback={
                  <Label style={{ color: colors.danger }}>{t('kill')}</Label>
                }
              />
            </Pressable>
          ),
        }}
      />
      <View
        style={{
          flexDirection: 'row',
          alignItems: 'center',
          gap: 8,
          paddingHorizontal: 16,
          paddingVertical: 4,
        }}
      >
        <View
          style={{
            flex: 1,
            flexDirection: 'row',
            alignItems: 'center',
            gap: 8,
          }}
        >
          <Dot
            color={
              ended
                ? colors.muted
                : connected
                  ? ready
                    ? green
                    : amber
                  : colors.danger
            }
          />
          <Label muted style={{ fontSize: 13 }} numberOfLines={1}>
            {ended ? t('ended') : connected ? t('online') : t('offline')}
          </Label>
        </View>
        <Segmented<'cli' | 'chat'>
          value={chat ? 'chat' : 'cli'}
          onChange={setMode}
          options={[
            {
              value: 'cli',
              label: 'CLI',
              symbol: { ios: 'apple.terminal', android: 'terminal' },
            },
            {
              value: 'chat',
              label: t('chat'),
              symbol: { ios: 'bubble.left.and.bubble.right', android: 'forum' },
              disabled: !chatSupported,
            },
          ]}
        />
        <View style={{ flex: 1, alignItems: 'flex-end' }}>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={t('reconnect')}
            disabled={!connected}
            onPress={() => {
              setEnded(false);
              void client.watchTerminal(id).catch(fail);
            }}
            hitSlop={10}
            style={({ pressed }) => ({
              padding: 6,
              opacity: !connected ? 0.35 : pressed ? 0.6 : 1,
            })}
          >
            <SymbolView
              name={{ ios: 'arrow.clockwise', android: 'refresh' }}
              size={18}
              tintColor={colors.accent}
              fallback={<Label style={{ color: colors.accent }}>{t('reconnect')}</Label>}
            />
          </Pressable>
        </View>
      </View>
      {chat && (
        <ChatView transcript={transcript} agentState={session?.agentState} />
      )}
      <View style={chat ? { height: 0, overflow: 'hidden' } : { flex: 1 }}>
        <TerminalView
          ref={terminal}
          id={id}
          cols={session?.cols ?? 80}
          rows={session?.rows ?? 24}
          font={font}
          onFit={setFitted}
          enabled={enabled}
          onError={(error) => {
            setReady(false);
            fail(error);
          }}
          onReady={() => setReady(true)}
          onReset={() => setReady(false)}
          onEnd={() => setEnded(true)}
        />
      </View>
      <View
        style={{
          paddingTop: 8,
          paddingBottom: keyboard.open ? 8 : Math.max(10, insets.bottom),
          gap: 8,
          borderTopWidth: 1,
          borderColor: colors.border,
        }}
      >
        {!chat && font === 'fit' && fitted < SMALL_FONT && !keyboard.open && (
          <Label muted style={{ fontSize: 11, paddingHorizontal: 12 }} numberOfLines={2}>
            {t('wideTerminal')}
          </Label>
        )}
        {session?.agentState === 'waiting' && (
          <ScrollView
            horizontal
            keyboardShouldPersistTaps="always"
            showsHorizontalScrollIndicator={false}
            contentContainerStyle={{ paddingHorizontal: 12, gap: 6 }}
          >
            <Label muted style={{ fontSize: 12, alignSelf: 'center' }}>
              {t('agentWaiting')}
            </Label>
            {quick.map(([label, data]) => (
              <KeyCap
                key={label}
                label={label}
                disabled={!enabled || busy}
                onPress={() => void input(data)}
              />
            ))}
          </ScrollView>
        )}
        {!chat && (
          <>
            <ScrollView
              horizontal
              keyboardShouldPersistTaps="always"
              showsHorizontalScrollIndicator={false}
              contentContainerStyle={{ paddingHorizontal: 12, gap: 6 }}
            >
              <KeyCap
                label="Ctrl"
                active={ctrl}
                disabled={!enabled}
                onPress={() => setCtrl(!ctrl)}
              />
              {keys.map(([label, data]) => (
                <KeyCap
                  key={label}
                  label={label}
                  disabled={!enabled || busy}
                  onPress={() => void input(data)}
                />
              ))}
            </ScrollView>
            {!keyboard.open && (
            <View style={{ flexDirection: 'row', paddingHorizontal: 12 }}>
              <Tool
                label={t('find')}
                symbol={{ ios: 'magnifyingglass', android: 'search' }}
                active={finding}
                onPress={() => setFinding(!finding)}
              />
              <Tool
                label={t('copy')}
                symbol={{ ios: 'doc.on.doc', android: 'content_copy' }}
                onPress={() => terminal.current?.send({ type: 'copy' })}
              />
              <Tool
                label={t('selectAll')}
                symbol={{ ios: 'selection.pin.in.out', android: 'select_all' }}
                onPress={() => terminal.current?.send({ type: 'selectAll' })}
              />
              <Tool
                label={t('bottom')}
                symbol={{
                  ios: 'arrow.down.to.line',
                  android: 'vertical_align_bottom',
                }}
                onPress={() => terminal.current?.send({ type: 'bottom' })}
              />
              <Tool
                label={`${t('font')} −`}
                symbol={{
                  ios: 'textformat.size.smaller',
                  android: 'text_decrease',
                }}
                onPress={() => resize(-1)}
              />
              <Tool
                label={`${t('font')} +`}
                symbol={{
                  ios: 'textformat.size.larger',
                  android: 'text_increase',
                }}
                onPress={() => resize(1)}
              />
              <Tool
                label={t('fitWidth')}
                symbol={{
                  ios: 'arrow.left.and.right.square',
                  android: 'fit_screen',
                }}
                active={font === 'fit'}
                onPress={() => void configure({ terminalFont: font === 'fit' ? Math.max(MIN_MANUAL_FONT, Math.round(fitted)) : 'fit' })}
              />
            </View>
            )}
          </>
        )}
        {finding && !chat && (
          <Pill
            value={search}
            onChangeText={setSearch}
            placeholder={t('find')}
            symbol={{ ios: 'magnifyingglass', android: 'search' }}
            label={t('find')}
            onSubmit={() =>
              terminal.current?.send({ type: 'search', data: search })
            }
          />
        )}
        {!keyboard.open && (
          <Label muted style={{ fontSize: 11, paddingHorizontal: 12 }} numberOfLines={2}>
            {[selected?.name, project?.name, workspace?.name, workspace?.branch, session?.nickname ?? session?.label].filter(Boolean).join(' · ')}
          </Label>
        )}
        <PromptBox
          value={prompt}
          onChangeText={setPrompt}
          placeholder={chat ? t('messageAgent') : t('prompt')}
          editable={draftReady}
          busy={busy}
          canSend={enabled && draftReady && (prompt.length > 0 || attach.items.length > 0)}
          label={t('send')}
          onSend={send}
          attachments={attach.items}
          onAttach={attach.supported ? attach.add : undefined}
          onRemove={attach.remove}
          status={attach.status}
        />
      </View>
    </View>
  );
}
