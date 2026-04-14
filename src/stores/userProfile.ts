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
  authMethod: "token" | "ssh";
  secretStored: boolean;
}

export interface LocalAccount {
  id: string;
  name: string;
  email: string | null;
}

type LocalAccountsState = {
  accounts: LocalAccount[];
  activeId: string | null;
};

export const userProfile = ref<UserProfile>({ name: "", email: "" });
export const gitAccounts = ref<GitHostAccount[]>([]);
export const localAccounts = ref<LocalAccount[]>([]);
export const activeLocalAccountId = ref<string | null>(null);

export async function loadUserProfile() {
  try {
    userProfile.value = await invoke<UserProfile>("get_user_profile");
    const rawAccounts = await invoke<GitHostAccount[]>("get_git_accounts");
    gitAccounts.value = (rawAccounts ?? []).map((acc) => ({
      ...acc,
      authMethod: acc.authMethod === "ssh" ? "ssh" : "token",
      secretStored: !!acc.secretStored,
    }));
    const la = await invoke<LocalAccountsState>("get_local_accounts");
    localAccounts.value = la.accounts ?? [];
    activeLocalAccountId.value = la.activeId ?? null;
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

export async function persistLocalAccounts() {
  await invoke("set_local_accounts", {
    data: {
      accounts: localAccounts.value,
      activeId: activeLocalAccountId.value,
    },
  });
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
    authMethod: "token",
    secretStored: false,
  });
}

export function removeGitAccount(index: number) {
  gitAccounts.value.splice(index, 1);
}

export function addLocalAccount() {
  const id = crypto.randomUUID();
  localAccounts.value.push({
    id,
    name: "",
    email: null,
  });
  if (!activeLocalAccountId.value) {
    activeLocalAccountId.value = id;
  }
}

export function removeLocalAccount(index: number) {
  const id = localAccounts.value[index]?.id ?? null;
  localAccounts.value.splice(index, 1);
  if (id && activeLocalAccountId.value === id) {
    activeLocalAccountId.value = localAccounts.value[0]?.id ?? null;
  }
}
