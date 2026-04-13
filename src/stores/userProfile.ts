import { invoke } from "@tauri-apps/api/core";
import { ref } from "vue";

export interface UserProfile {
  name: string;
  email: string;
}

export interface GitHostAccount {
  id: string;
  provider: string;
  host: string;
  username: string;
  email: string | null;
}

export const userProfile = ref<UserProfile>({ name: "", email: "" });
export const gitAccounts = ref<GitHostAccount[]>([]);

export async function loadUserProfile() {
  try {
    userProfile.value = await invoke<UserProfile>("get_user_profile");
    gitAccounts.value = await invoke<GitHostAccount[]>("get_git_accounts");
  } catch {
    /* Web preview without Tauri */
  }
}

export async function persistUserProfile() {
  await invoke("set_user_profile", { profile: userProfile.value });
}

export async function persistGitAccounts() {
  await invoke("set_git_accounts", { accounts: gitAccounts.value });
}

export function defaultHostForProvider(provider: string): string {
  switch (provider) {
    case "github":
      return "github.com";
    case "gitlab":
      return "gitlab.com";
    case "bitbucket":
      return "bitbucket.org";
    default:
      return "";
  }
}

export function addGitAccount() {
  gitAccounts.value.push({
    id: crypto.randomUUID(),
    provider: "github",
    host: defaultHostForProvider("github"),
    username: "",
    email: null,
  });
}

export function removeGitAccount(index: number) {
  gitAccounts.value.splice(index, 1);
}
