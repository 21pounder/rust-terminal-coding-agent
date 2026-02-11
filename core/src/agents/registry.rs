//! AgentRegistry - Lazy-initialized agent storage

use crate::agents::base::MultiAgent;
use crate::agents::types::SubagentType;
use crate::config::ResolvedLlmConfig;
use crate::runtime::bus::MessageBus;
use crate::runtime::shared::SharedContext;
use std::collections::HashMap;
use std::sync::Arc;

/// Registry that lazily initializes and stores agents
pub struct AgentRegistry {
    agents: HashMap<SubagentType, Box<dyn MultiAgent>>,
    bus: Arc<MessageBus>,
    shared_context: Arc<SharedContext>,
    llm_config: ResolvedLlmConfig,
    project_path: String,
}

impl AgentRegistry {
    pub fn new(
        llm_config: ResolvedLlmConfig,
        bus: Arc<MessageBus>,
        shared_context: Arc<SharedContext>,
        project_path: String,
    ) -> Self {
        Self {
            agents: HashMap::new(),
            bus,
            shared_context,
            llm_config,
            project_path,
        }
    }

    /// Get or create an agent of the given type
    pub async fn get(
        &mut self,
        agent_type: SubagentType,
    ) -> crate::error::Result<&mut Box<dyn MultiAgent>> {
        if !self.agents.contains_key(&agent_type) {
            let agent = self.create_agent(agent_type).await?;
            self.agents.insert(agent_type, agent);
        }
        Ok(self.agents.get_mut(&agent_type).unwrap())
    }

    /// Get the coordinator agent
    pub async fn get_coordinator(
        &mut self,
    ) -> crate::error::Result<&mut Box<dyn MultiAgent>> {
        self.get(SubagentType::Coordinator).await
    }

    /// Get the reader agent
    pub async fn get_reader(
        &mut self,
    ) -> crate::error::Result<&mut Box<dyn MultiAgent>> {
        self.get(SubagentType::Reader).await
    }

    /// Get the coder agent
    pub async fn get_coder(
        &mut self,
    ) -> crate::error::Result<&mut Box<dyn MultiAgent>> {
        self.get(SubagentType::Coder).await
    }

    /// Get the reviewer agent
    pub async fn get_reviewer(
        &mut self,
    ) -> crate::error::Result<&mut Box<dyn MultiAgent>> {
        self.get(SubagentType::Reviewer).await
    }

    async fn create_agent(
        &self,
        agent_type: SubagentType,
    ) -> crate::error::Result<Box<dyn MultiAgent>> {
        let bus = self.bus.clone();
        let ctx = self.shared_context.clone();
        let llm = self.llm_config.clone();
        let path = self.project_path.clone();

        match agent_type {
            SubagentType::Coordinator => {
                let agent =
                    crate::agents::coordinator::CoordinatorAgent::new(llm, bus, ctx, path).await?;
                Ok(Box::new(agent))
            }
            SubagentType::Reader => {
                let agent =
                    crate::agents::reader::ReaderAgent::new(llm, bus, ctx, path).await?;
                Ok(Box::new(agent))
            }
            SubagentType::Coder => {
                let agent =
                    crate::agents::coder::CoderAgent::new(llm, bus, ctx, path).await?;
                Ok(Box::new(agent))
            }
            SubagentType::Reviewer => {
                let agent =
                    crate::agents::reviewer::ReviewerAgent::new(llm, bus, ctx, path).await?;
                Ok(Box::new(agent))
            }
        }
    }
}
