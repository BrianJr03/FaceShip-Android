package jr.brian.faceship.settings

import java.io.File
import javax.xml.parsers.DocumentBuilderFactory
import jr.brian.faceship.loadouts.PrefsLoadoutRepository
import jr.brian.faceship.touch.TouchLayoutStore
import org.junit.Assert.assertEquals
import org.junit.Test
import org.w3c.dom.Element

class BackupRulesTest {

    private val expected = setOf(
        "sharedpref" to "${PrefsSettingsRepository.PREFS}.xml",
        "sharedpref" to "${PrefsLoadoutRepository.PREFS}.xml",
        "file" to TouchLayoutStore.FILE_NAME,
    )

    @Test
    fun `cloud backup and device transfer keep only settings, loadouts and touch layouts`() {
        val root = parse(DATA_EXTRACTION_RULES)
        for (section in listOf(CLOUD_BACKUP, DEVICE_TRANSFER)) {
            val element = root.getElementsByTagName(section).item(0) as Element
            assertEquals(section, expected, element.includes())
            assertEquals(section, 0, element.getElementsByTagName(EXCLUDE).length)
        }
    }

    @Test
    fun `the old backup format keeps the same set`() {
        val root = parse(FULL_BACKUP_CONTENT)
        assertEquals(expected, root.includes())
        assertEquals(0, root.getElementsByTagName(EXCLUDE).length)
    }

    private fun parse(name: String): Element =
        DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File(XML_DIR, name)).documentElement

    private fun Element.includes(): Set<Pair<String, String>> {
        val nodes = getElementsByTagName(INCLUDE)
        return (0 until nodes.length).map { index ->
            val include = nodes.item(index) as Element
            include.getAttribute(DOMAIN) to include.getAttribute(PATH)
        }.toSet()
    }

    private companion object {
        const val XML_DIR = "src/main/res/xml"
        const val DATA_EXTRACTION_RULES = "data_extraction_rules.xml"
        const val FULL_BACKUP_CONTENT = "full_backup_content.xml"
        const val CLOUD_BACKUP = "cloud-backup"
        const val DEVICE_TRANSFER = "device-transfer"
        const val INCLUDE = "include"
        const val EXCLUDE = "exclude"
        const val DOMAIN = "domain"
        const val PATH = "path"
    }
}
