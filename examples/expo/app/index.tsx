import { useProtodactylState } from "@protodactyl/react-native";
import { useRouter } from "expo-router";
import { Pressable, StyleSheet, Text, TextInput, View } from "react-native";
import { lightColors, radius, spacing, typography } from "../src/tokens";

export default function Login() {
  const router = useRouter();
  const state = useProtodactylState();
  const emailHelper = state === "error" ? "Enter a valid email" : "";

  return (
    <View testID="root" style={styles.root}>
      <Text testID="title" role="heading" style={styles.headline}>
        Welcome back
      </Text>
      <View testID="email" style={styles.field}>
        <Text testID="email.label" style={styles.body}>
          Email
        </Text>
        <TextInput testID="email.input" style={styles.input} />
        <Text testID="email.helper" style={[styles.body, styles.helper]}>
          {emailHelper}
        </Text>
      </View>
      <View testID="password" style={styles.field}>
        <Text testID="password.label" style={styles.body}>
          Password
        </Text>
        <TextInput testID="password.input" secureTextEntry style={styles.input} />
        <Text testID="password.helper" style={[styles.body, styles.helper]} />
      </View>
      <View testID="spacer" style={styles.spacer} />
      <Pressable
        testID="submit"
        role="button"
        style={styles.submit}
        onPress={() => router.push("/home")}
      >
        <Text testID="submit.label" style={styles.label}>
          Sign in
        </Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  root: {
    flex: 1,
    gap: spacing.md,
    padding: spacing.lg,
    alignItems: "stretch",
    backgroundColor: lightColors.surface,
  },
  headline: {
    ...typography.headline,
    color: lightColors.onSurface,
  },
  body: {
    ...typography.body,
    color: lightColors.onSurface,
  },
  label: {
    ...typography.label,
    color: lightColors.onPrimary,
  },
  field: {
    gap: spacing.sm,
    alignItems: "stretch",
  },
  helper: {
    minHeight: typography.body.lineHeight,
  },
  input: {
    height: 48,
    paddingHorizontal: spacing.md,
    borderWidth: 1,
    borderColor: lightColors.onSurface,
    borderRadius: radius.md,
    color: lightColors.onSurface,
    fontFamily: typography.body.fontFamily,
    outlineStyle: "none",
  },
  spacer: {
    flex: 1,
  },
  submit: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: spacing.sm,
    height: 48,
    paddingVertical: 12,
    paddingHorizontal: 20,
    borderRadius: radius.md,
    backgroundColor: lightColors.primary,
  },
});
