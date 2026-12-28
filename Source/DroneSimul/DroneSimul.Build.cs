// Copyright 2026 etherFPV contributors. Apache-2.0.
using UnrealBuildTool;

public class DroneSimul : ModuleRules
{
	public DroneSimul(ReadOnlyTargetRules Target) : base(Target)
	{
		PCHUsage = PCHUsageMode.UseExplicitOrSharedPCHs;
		PublicDependencyModuleNames.AddRange(new[] { "Core", "CoreUObject", "Engine" });
		// Jeu empaqueté : fichiers que l'éditeur prend dans le dépôt. Rust et Betaflight lisent les leurs hors du .pak.
		if (Target.Type == TargetType.Game)
		{
			foreach (string Dossier in new[] { "Simulateur", "Betaflight", "extensions" })
			{
				RuntimeDependencies.Add("$(ProjectDir)/" + Dossier + "/...", StagedFileType.NonUFS);
			}
			RuntimeDependencies.Add("$(ProjectDir)/Plugins/DroneUi/Resources/...", StagedFileType.UFS);
		}
	}
}
