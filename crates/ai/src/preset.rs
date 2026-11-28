#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderPreset {
    OpenAi,
    OpenRouter,
    Groq,
    Together,
    AzureOpenAi,
    Ollama,
    LmStudio,
    Custom,
}

impl ProviderPreset {
    pub const ALL: [ProviderPreset; 8] = [
        ProviderPreset::OpenAi,
        ProviderPreset::OpenRouter,
        ProviderPreset::Groq,
        ProviderPreset::Together,
        ProviderPreset::AzureOpenAi,
        ProviderPreset::Ollama,
        ProviderPreset::LmStudio,
        ProviderPreset::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ProviderPreset::OpenAi => "openai",
            ProviderPreset::OpenRouter => "openrouter",
            ProviderPreset::Groq => "groq",
            ProviderPreset::Together => "together",
            ProviderPreset::AzureOpenAi => "azure",
            ProviderPreset::Ollama => "ollama",
            ProviderPreset::LmStudio => "lmstudio",
            ProviderPreset::Custom => "custom",
        }
    }

    pub fn parse(id: &str) -> Self {
        Self::ALL.into_iter().find(|preset| preset.id() == id).unwrap_or(ProviderPreset::Custom)
    }

    pub fn label(self) -> &'static str {
        match self {
            ProviderPreset::OpenAi => "OpenAI",
            ProviderPreset::OpenRouter => "OpenRouter",
            ProviderPreset::Groq => "Groq",
            ProviderPreset::Together => "Together",
            ProviderPreset::AzureOpenAi => "Azure OpenAI",
            ProviderPreset::Ollama => "Ollama (local)",
            ProviderPreset::LmStudio => "LM Studio (local)",
            ProviderPreset::Custom => "Custom",
        }
    }

    pub fn default_base_url(self) -> &'static str {
        match self {
            ProviderPreset::OpenAi => "https://api.openai.com/v1",
            ProviderPreset::OpenRouter => "https://openrouter.ai/api/v1",
            ProviderPreset::Groq => "https://api.groq.com/openai/v1",
            ProviderPreset::Together => "https://api.together.xyz/v1",
            ProviderPreset::AzureOpenAi => "https://YOUR-RESOURCE.openai.azure.com/openai/deployments/YOUR-DEPLOYMENT",
            ProviderPreset::Ollama => "http://localhost:11434/v1",
            ProviderPreset::LmStudio => "http://localhost:1234/v1",
            ProviderPreset::Custom => "",
        }
    }

    pub fn needs_key(self) -> bool {
        !matches!(self, ProviderPreset::Ollama | ProviderPreset::LmStudio)
    }

    pub fn is_local(self) -> bool {
        matches!(self, ProviderPreset::Ollama | ProviderPreset::LmStudio)
    }

    pub fn is_azure(self) -> bool {
        matches!(self, ProviderPreset::AzureOpenAi)
    }
}
