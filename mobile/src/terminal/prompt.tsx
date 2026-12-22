import { useEffect, useState, type ComponentRef, type RefObject } from 'react';
import {
  ActivityIndicator,
  Keyboard,
  Platform,
  Pressable,
  TextInput,
  View,
  type KeyboardEvent,
} from 'react-native';
import { SymbolView } from 'expo-symbols';
import { Image } from 'expo-image';
import { useApp } from '../ui/provider';
import { Label } from '../ui/components';
import type { Attachment } from './attach';

/** Lines the prompt grows to before it scrolls. */
const MAX_LINES = 6;
const LINE_HEIGHT = 20;

/**
 * Space the open keyboard covers at the bottom of `view`. It is 0 when the
 * system already made the window smaller, so the layout never moves twice.
 */
export type ViewRef = RefObject<ComponentRef<typeof View> | null>;

export function useKeyboardInset(view: ViewRef): { inset: number; open: boolean } {
  const [inset, setInset] = useState(0);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const show = (e: KeyboardEvent) => {
      const top = e.endCoordinates.screenY;
      setOpen(e.endCoordinates.height > 0);
      view.current?.measureInWindow((_x, y, _w, height) => {
        setInset(Math.max(0, y + height - top));
      });
    };
    const hide = () => {
      setInset(0);
      setOpen(false);
    };
    const ios = Platform.OS === 'ios';
    const subs = [
      Keyboard.addListener(ios ? 'keyboardWillShow' : 'keyboardDidShow', show),
      Keyboard.addListener(ios ? 'keyboardWillChangeFrame' : 'keyboardDidChangeFrame', show),
      Keyboard.addListener(ios ? 'keyboardWillHide' : 'keyboardDidHide', hide),
    ];
    return () => subs.forEach((s) => s.remove());
  }, [view]);
  return { inset, open };
}

/**
 * The prompt field: it grows with the text, Return makes a new line, and the
 * Send button sends. It stays editable while a prompt is sent, so the
 * keyboard stays open.
 */
export function PromptBox({
  value,
  onChangeText,
  placeholder,
  editable,
  busy,
  canSend,
  label,
  onSend,
  attachments = [],
  onAttach,
  onRemove,
  status,
}: {
  value: string;
  onChangeText(text: string): void;
  placeholder: string;
  editable: boolean;
  busy: boolean;
  canSend: boolean;
  label: string;
  onSend(): void;
  attachments?: Attachment[];
  /** Shown only when the desktop takes images. */
  onAttach?: () => void;
  onRemove?: (index: number) => void;
  /** Upload progress, shown above the field. */
  status?: string;
}) {
  const { colors } = useApp();
  const [height, setHeight] = useState(LINE_HEIGHT);
  const disabled = !canSend || busy;
  return (
    <View style={{ gap: 6 }}>
      {(attachments.length > 0 || status) && (
        <View style={{ flexDirection: 'row', alignItems: 'center', gap: 8, marginHorizontal: 16 }}>
          {attachments.map((a, i) => (
            <View key={a.uri}>
              <Image source={{ uri: a.uri }} style={{ width: 48, height: 48, borderRadius: 8 }} contentFit="cover" />
              {!busy && onRemove && (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel="Remove image"
                  onPress={() => onRemove(i)}
                  hitSlop={8}
                  style={{ position: 'absolute', top: -6, right: -6, width: 20, height: 20, borderRadius: 10, alignItems: 'center', justifyContent: 'center', backgroundColor: colors.text }}
                >
                  <SymbolView name={{ ios: 'xmark', android: 'close' }} size={11} tintColor={colors.bg} fallback={null} />
                </Pressable>
              )}
            </View>
          ))}
          {status && (
            <Label muted style={{ fontSize: 12 }}>
              {status}
            </Label>
          )}
        </View>
      )}
    <View
      style={{
        flexDirection: 'row',
        alignItems: 'flex-end',
        gap: 8,
        marginHorizontal: 12,
        paddingLeft: 16,
        paddingRight: 5,
        paddingVertical: 5,
        minHeight: 46,
        borderRadius: 23,
        borderWidth: 1,
        borderColor: colors.border,
        backgroundColor: colors.card,
      }}
    >
      {onAttach && (
        <Pressable
          accessibilityRole="button"
          accessibilityLabel="Attach image"
          disabled={busy}
          onPress={onAttach}
          hitSlop={6}
          style={({ pressed }) => ({ marginLeft: -8, width: 32, height: 36, alignItems: 'center', justifyContent: 'center', opacity: busy ? 0.35 : pressed ? 0.6 : 1 })}
        >
          <SymbolView name={{ ios: 'photo.badge.plus', android: 'add_photo_alternate' }} size={20} tintColor={colors.muted} fallback={null} />
        </Pressable>
      )}
      <TextInput
        value={value}
        onChangeText={onChangeText}
        placeholder={placeholder}
        placeholderTextColor={colors.muted}
        editable={editable}
        multiline
        submitBehavior="newline"
        autoCapitalize="none"
        autoCorrect={false}
        onContentSizeChange={(e) =>
          setHeight(Math.min(MAX_LINES * LINE_HEIGHT, Math.max(LINE_HEIGHT, e.nativeEvent.contentSize.height)))
        }
        style={{
          flex: 1,
          color: colors.text,
          fontSize: 15,
          lineHeight: LINE_HEIGHT,
          height,
          marginVertical: 8,
          paddingTop: 0,
          paddingBottom: 0,
          textAlignVertical: 'top',
        }}
      />
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        accessibilityState={{ disabled, busy }}
        disabled={disabled}
        onPress={onSend}
        hitSlop={6}
        style={({ pressed }) => ({
          width: 36,
          height: 36,
          borderRadius: 18,
          alignItems: 'center',
          justifyContent: 'center',
          backgroundColor: colors.accent,
          opacity: !canSend ? 0.35 : pressed ? 0.7 : 1,
        })}
      >
        {busy ? (
          <ActivityIndicator size="small" color={colors.onAccent} />
        ) : (
          <SymbolView
            name={{ ios: 'arrow.up', android: 'arrow_upward' }}
            size={18}
            tintColor={colors.onAccent}
            fallback={null}
          />
        )}
      </Pressable>
    </View>
    </View>
  );
}
