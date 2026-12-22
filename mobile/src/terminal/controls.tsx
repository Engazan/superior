import { Platform, Pressable, Text, TextInput, View } from 'react-native';
import { SymbolView, type SymbolViewProps } from 'expo-symbols';
import { useApp } from '../ui/provider';
import { Label } from '../ui/components';

export function KeyCap({
  label,
  onPress,
  disabled,
  active = false,
}: {
  label: string;
  onPress(): void;
  disabled?: boolean;
  active?: boolean;
}) {
  const { colors } = useApp();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ selected: active, disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => ({
        minWidth: 44,
        height: 36,
        paddingHorizontal: 10,
        alignItems: 'center',
        justifyContent: 'center',
        borderRadius: 10,
        borderWidth: 1,
        borderColor: active ? colors.accent : colors.border,
        backgroundColor: active ? colors.accent : colors.card,
        opacity: disabled ? 0.35 : pressed ? 0.6 : 1,
      })}
    >
      <Text
        style={{
          color: active ? colors.onAccent : colors.text,
          fontSize: 14,
          fontWeight: '600',
          fontFamily: Platform.OS === 'ios' ? 'Menlo' : 'monospace',
        }}
      >
        {label}
      </Text>
    </Pressable>
  );
}
export function Tool({
  label,
  symbol,
  onPress,
  active = false,
}: {
  label: string;
  symbol: SymbolViewProps['name'];
  onPress(): void;
  active?: boolean;
}) {
  const { colors } = useApp();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      hitSlop={6}
      style={({ pressed }) => ({
        flex: 1,
        alignItems: 'center',
        paddingVertical: 8,
        borderRadius: 10,
        backgroundColor: active ? colors.card : 'transparent',
        opacity: pressed ? 0.6 : 1,
      })}
    >
      <SymbolView
        name={symbol}
        size={20}
        tintColor={active ? colors.accent : colors.muted}
        fallback={<Label muted>{label}</Label>}
      />
    </Pressable>
  );
}
export function Pill({
  value,
  onChangeText,
  placeholder,
  editable = true,
  symbol,
  label,
  disabled = false,
  onSubmit,
}: {
  value: string;
  onChangeText(text: string): void;
  placeholder: string;
  editable?: boolean;
  symbol: SymbolViewProps['name'];
  label: string;
  disabled?: boolean;
  onSubmit(): void;
}) {
  const { colors } = useApp();
  return (
    <View
      style={{
        flexDirection: 'row',
        alignItems: 'center',
        gap: 8,
        marginHorizontal: 12,
        paddingLeft: 16,
        paddingRight: 5,
        minHeight: 46,
        borderRadius: 23,
        borderWidth: 1,
        borderColor: colors.border,
        backgroundColor: colors.card,
      }}
    >
      <TextInput
        value={value}
        onChangeText={onChangeText}
        placeholder={placeholder}
        placeholderTextColor={colors.muted}
        editable={editable}
        autoCapitalize="none"
        autoCorrect={false}
        returnKeyType="send"
        onSubmitEditing={onSubmit}
        submitBehavior="submit"
        style={{
          flex: 1,
          color: colors.text,
          fontSize: 15,
          paddingVertical: 10,
        }}
      />
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={label}
        disabled={disabled}
        onPress={onSubmit}
        style={({ pressed }) => ({
          width: 36,
          height: 36,
          borderRadius: 18,
          alignItems: 'center',
          justifyContent: 'center',
          backgroundColor: colors.accent,
          opacity: disabled ? 0.35 : pressed ? 0.7 : 1,
        })}
      >
        <SymbolView
          name={symbol}
          size={18}
          tintColor={colors.onAccent}
          fallback={null}
        />
      </Pressable>
    </View>
  );
}
