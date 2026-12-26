import { useFonts } from "expo-font";
import { Stack } from "expo-router";

const inter = [
  {
    fontFamily: "Inter",
    fontDefinitions: [
      { path: require("../assets/fonts/Inter-Regular.ttf"), weight: 400 },
      { path: require("../assets/fonts/Inter-Medium.ttf"), weight: 500 },
      { path: require("../assets/fonts/Inter-SemiBold.ttf"), weight: 600 },
      { path: require("../assets/fonts/Inter-Bold.ttf"), weight: 700 },
    ],
  },
];

export default function RootLayout() {
  const [loaded] = useFonts(inter);
  if (!loaded) return null;
  return <Stack screenOptions={{ headerShown: false, animation: "none" }} />;
}
