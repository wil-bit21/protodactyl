import { StyleSheet, Text, View } from "react-native";
import { lightColors, spacing, typography } from "../src/tokens";

export default function Home() {
  return (
    <View testID="root" style={styles.root}>
      <Text testID="greeting" role="heading" style={styles.headline}>
        Hi, Sam
      </Text>
    </View>
  );
}

const styles = StyleSheet.create({
  root: {
    flex: 1,
    gap: spacing.md,
    padding: 24,
    alignItems: "flex-start",
    backgroundColor: lightColors.surface,
  },
  headline: {
    ...typography.headline,
    color: lightColors.onSurface,
  },
});
